// CrowMD's page: one editor and one preview, driven by the Android app.
// The app calls window.crow.*; answers and events go back as messages.
import { defaultKeymap, history, historyKeymap, indentLess, indentMore, indentWithTab, redo, redoDepth, undo, undoDepth } from "@codemirror/commands";
import { ensureSyntaxTree, indentUnit, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { openSearchPanel, searchKeymap } from "@codemirror/search";
import { Annotation, Compartment, EditorState, Transaction } from "@codemirror/state";
import { EditorView, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { countWords, outline } from "./analysis.js";
import { setDiagramTheme } from "./drawing.js";
import * as format from "./format.js";
import { createRenderer } from "./html.js";
import { linkButton } from "./links.js";
import { baseUrl, redrawAll, setFocused, sourceLook, writeLook } from "./rich.js";
import { finder } from "./search.js";
import { codeHighlighter, markdownHighlighter, markdownLanguage } from "./syntax.js";
import { makeTheme } from "./theme.js";

const post = (t, data) => window.crowHost?.postMessage(JSON.stringify({ t, ...data }));

const $ = (id) => document.getElementById(id);
const panes = $("Panes");

let settings = { palette: null, dark: false, accent: "#1c71d8", serif: true, fontSize: 17, tabWidth: 4, sync: true };
let theme = null;
let mode = "write";
let current = null; // id of the tab on show
const tabs = new Map(); // id -> { state, scroll, base }

// ───────────── editor ─────────────

const look = new Compartment();
const prefs = new Compartment();
const base = new Compartment();
const keys = new Compartment();
/** Changes that come from the file, not from the person. */
const fromFile = Annotation.define();

let vim = null; // loaded when first turned on

const run = (make) => (view) => {
  view.dispatch(view.state.update(make(view.state), { scrollIntoView: true, userEvent: "input.format" }));
  return true;
};

const commands = {
  undo,
  redo,
  indent: indentMore,
  outdent: indentLess,
  bold: run((s) => format.wrap(s, "**")),
  italic: run((s) => format.wrap(s, "*")),
  strike: run((s) => format.wrap(s, "~~")),
  code: run((s) => format.wrap(s, "`")),
  math: run((s) => format.wrap(s, "$")),
  link: run(format.link),
  heading: run(format.cycleHeading),
  heading0: run((s) => format.heading(s, 0)),
  heading1: run((s) => format.heading(s, 1)),
  heading2: run((s) => format.heading(s, 2)),
  heading3: run((s) => format.heading(s, 3)),
  bullet: run((s) => format.list(s, "bullet")),
  number: run((s) => format.list(s, "number")),
  task: run((s) => format.list(s, "task")),
  quote: run(format.quote),
  codeblock: run(format.codeBlock),
  find: openSearchPanel,
};

const formatKeys = keymap.of([
  { key: "Mod-b", run: commands.bold },
  { key: "Mod-i", run: commands.italic },
  { key: "Mod-e", run: commands.code },
  { key: "Mod-k", run: commands.link },
  { key: "Mod-h", run: openSearchPanel },
  ...[0, 1, 2, 3].map((n) => ({ key: `Mod-Alt-${n}`, run: commands[`heading${n}`] })),
]);

const lookFor = () => (mode === "write" ? writeLook : sourceLook);
const prefsFor = () => [
  settings.lineNumbers ? lineNumbers() : [],
  settings.highlightLine ? highlightActiveLine() : [],
  EditorState.tabSize.of(settings.tabWidth),
  indentUnit.of(" ".repeat(settings.tabWidth)),
];
const vimFor = () => (settings.vim && vim ? vim.extension() : []);

const files = (list) => Array.from(list || []).filter((f) => f.type.startsWith("image/"));

function sendImages(list) {
  for (const file of list) {
    const reader = new FileReader();
    reader.onload = () => post("image", { id: current, name: file.name || "", type: file.type, data: String(reader.result).split(",")[1] });
    reader.readAsDataURL(file);
  }
}

const extensions = () => [
  keys.of(vimFor()),
  formatKeys,
  history(),
  finder,
  keymap.of([...searchKeymap, ...defaultKeymap, ...historyKeymap, indentWithTab]),
  EditorView.lineWrapping,
  EditorView.contentAttributes.of({ spellcheck: "true", autocorrect: "on", autocapitalize: "sentences", "aria-label": "Note" }),
  markdownLanguage(),
  syntaxHighlighting(markdownHighlighter),
  syntaxHighlighting(codeHighlighter),
  linkButton((url) => post("link", { url })),
  base.of(baseUrl.of(null)),
  prefs.of(prefsFor()),
  look.of(lookFor()),
  EditorView.updateListener.of(updated),
  EditorView.domEventHandlers({
    paste(ev) {
      const images = files(ev.clipboardData?.files);
      if (!images.length) return false;
      ev.preventDefault();
      sendImages(images);
      return true;
    },
    drop(ev, v) {
      const images = files(ev.dataTransfer?.files);
      if (!images.length) return false;
      ev.preventDefault();
      const pos = v.posAtCoords({ x: ev.clientX, y: ev.clientY });
      if (pos != null) v.dispatch({ selection: { anchor: pos } });
      sendImages(images);
      return true;
    },
  }),
];

const view = new EditorView({ parent: $("Editor") });

function updated(u) {
  if (u.focusChanged) post("focus", { on: u.view.hasFocus });
  if (u.docChanged && !u.transactions.some((tr) => tr.annotation(fromFile))) {
    if (!textTimer) post("dirty", { id: current });
    clearTimeout(textTimer);
    textTimer = setTimeout(sendText, 400);
  }
  if (u.docChanged) {
    later("info", 250, sendInfo);
    if (showsPreview()) later("render", 120, render);
  } else if (syntaxTree(u.state) !== syntaxTree(u.startState)) {
    later("info", 250, sendInfo);
  }
  if (u.docChanged || u.selectionSet) later("cursor", 60, sendCursor);
}

const timers = new Map();
function later(name, ms, f) {
  clearTimeout(timers.get(name));
  timers.set(name, setTimeout(f, ms));
}

// ───────────── what the app hears ─────────────

let textTimer = 0;
const snapshot = () => ({ id: current, text: view.state.doc.toString(), pos: view.state.selection.main.head, top: topLine() });

function sendText() {
  clearTimeout(textTimer);
  textTimer = 0;
  if (current != null) post("change", snapshot());
}

let headings = [];
function sendInfo() {
  if (current == null) return;
  const { state } = view;
  headings = outline(state, ensureSyntaxTree(state, state.doc.length, 60) ?? syntaxTree(state));
  post("outline", { id: current, items: headings, words: countWords(state.doc.toString()) });
  sendCursor();
}

function sendCursor() {
  if (current == null) return;
  const { state } = view;
  const { head } = state.selection.main;
  const line = state.doc.lineAt(head);
  let section = -1;
  headings.forEach((h, i) => {
    if (h.line <= line.number) section = i;
  });
  post("cursor", {
    id: current, line: line.number, col: head - line.from + 1, section,
    undo: undoDepth(state) > 0, redo: redoDepth(state) > 0,
  });
}

// ───────────── scrolling ─────────────

/** First visible line, from 0, with the fraction of it that is past the top. */
function topLine() {
  const y = view.scrollDOM.getBoundingClientRect().top - view.documentTop;
  const block = view.lineBlockAtHeight(Math.max(0, y));
  const first = view.state.doc.lineAt(block.from).number;
  const lines = view.state.doc.lineAt(block.to).number - first + 1;
  const part = block.height ? Math.min(1, Math.max(0, (y - block.top) / block.height)) : 0;
  return first - 1 + part * lines;
}

let ownScroll = 0; // when we last scrolled the editor ourselves

function scrollToLine(line) {
  const n = Math.min(view.state.doc.lines, Math.max(1, Math.floor(line) + 1));
  const block = view.lineBlockAt(view.state.doc.line(n).from);
  const first = view.state.doc.lineAt(block.from).number;
  const lines = view.state.doc.lineAt(block.to).number - first + 1;
  const padding = view.documentTop - view.contentDOM.getBoundingClientRect().top;
  const y = line <= 0 ? 0 : padding + block.top + (Math.max(0, line + 1 - first) / lines) * block.height;
  ownScroll = performance.now();
  view.scrollDOM.scrollTop = y;
}

let scrolling = false;
view.scrollDOM.addEventListener("scroll", () => {
  if (mode !== "split" || !settings.sync || scrolling || performance.now() - ownScroll < 120) return;
  scrolling = true;
  requestAnimationFrame(() => {
    scrolling = false;
    page()?.scrollToLine(topLine() + 1);
  });
}, { passive: true });

// ───────────── preview ─────────────

let frame = null;
let frameReady = false;
const showsPreview = () => mode === "split" || mode === "preview";
const page = () => (frameReady ? frame.contentWindow.crowmd : null);

const toHtml = createRenderer(() => later("render", 30, render));

function render() {
  if (!showsPreview() || !page()) return;
  page().update(toHtml(view.state.doc.toString()));
}

/** Loads the preview page the first time a view shows it. */
function wake() {
  if (frame) return;
  frame = document.createElement("iframe");
  frame.src = "/web/preview.html";
  frame.title = "Preview";
  $("Preview").append(frame);
}

function fillPreview(line) {
  wake();
  if (!page()) return;
  page().setTheme(theme);
  page().setBase(tabs.get(current)?.base ?? location.origin + "/doc/none/");
  render();
  page().scrollToLine(line + 1);
}

window.addEventListener("message", (ev) => {
  if (!frame || ev.source !== frame.contentWindow || ev.origin !== location.origin) return;
  let msg;
  try {
    msg = JSON.parse(ev.data);
  } catch {
    return;
  }
  switch (msg.t) {
    case "ready":
      frameReady = true;
      fillPreview(topLine());
      break;
    case "scroll":
      previewLine = msg.line - 1;
      if (mode === "split" && settings.sync) scrollToLine(msg.line - 1);
      break;
    case "task": {
      const spec = format.toggleTask(view.state, msg.line);
      if (spec) view.dispatch(spec);
      break;
    }
    case "jump":
      if (mode === "split") goto(msg.line);
      break;
    case "copy":
    case "link":
      post(msg.t, msg);
      break;
  }
});

let previewLine = 0;

// The bar between the two panes.
{
  const bar = $("Divider");
  bar.addEventListener("pointerdown", (ev) => {
    ev.preventDefault();
    bar.setPointerCapture(ev.pointerId);
    panes.classList.add("resizing");
    const box = panes.getBoundingClientRect();
    const move = (e) => {
      const part = Math.min(0.75, Math.max(0.25, (e.clientX - box.left) / box.width));
      panes.style.setProperty("--split", `${(part * 100).toFixed(2)}%`);
    };
    const end = () => {
      panes.classList.remove("resizing");
      bar.removeEventListener("pointermove", move);
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", end, { once: true });
    bar.addEventListener("pointercancel", end, { once: true });
  });
}

// ───────────── called by the app ─────────────

function goto(number) {
  const line = view.state.doc.line(Math.min(view.state.doc.lines, Math.max(1, number)));
  if (mode === "preview") {
    page()?.scrollToLine(line.number);
    previewLine = line.number - 1;
    return;
  }
  view.dispatch({ selection: { anchor: line.from }, effects: EditorView.scrollIntoView(line.from, { y: "start", yMargin: 24 }) });
  if (mode === "split") page()?.scrollToLine(line.number);
}

function park() {
  if (current == null) return;
  if (textTimer) sendText();
  const tab = tabs.get(current);
  if (tab) {
    tab.top = mode === "preview" ? previewLine : topLine();
    tab.state = view.state;
  }
}

const refresh = () => [look.reconfigure(lookFor()), prefs.reconfigure(prefsFor()), keys.reconfigure(vimFor())];

/** Tells extensions that have just come in what they missed. */
function settle() {
  view.dispatch({ effects: setFocused.of(view.hasFocus) });
  if (settings.vim) vim?.attach(view);
}

window.crow = {
  async configure(next) {
    const before = settings;
    settings = { ...settings, ...next };
    theme = makeTheme(settings.palette, settings);
    const root = document.documentElement;
    for (const [k, v] of Object.entries(theme.vars)) root.style.setProperty(k, v);
    root.style.setProperty("--size", `${settings.fontSize}px`);
    root.classList.toggle("dark", settings.dark);
    root.classList.toggle("vim", !!settings.vim);
    setDiagramTheme(theme.mermaid);
    page()?.setTheme(theme);
    if (settings.vim && !vim) {
      vim = await import("./vim.js");
      vim.connect((mode, keys) => post("vim", { mode, keys }), (ask, arg) => {
        if (textTimer) sendText();
        post("ask", { id: current, ask, arg });
      });
    }
    if (before.vim && !settings.vim) post("vim", { mode: "", keys: "" });
    if (current == null) return;
    view.dispatch({ effects: [...refresh(), redrawAll()] });
    settle();
  },

  /** Adds a tab. `top` is the line it was scrolled to. */
  open({ id, text, pos = 0, top = 0, base: url = null }) {
    const state = EditorState.create({ doc: text, extensions: extensions() });
    const at = Math.min(Math.max(0, pos), state.doc.length);
    tabs.set(id, { state: state.update({ selection: { anchor: at } }).state, top, base: url });
  },

  /** Without `focus` the note comes up at rest, with every mark hidden. */
  show(id, focus = false) {
    const tab = tabs.get(id);
    if (!tab || id === current) return;
    // Vim's own gt and :bn must leave the next motion somewhere to go.
    focus ||= settings.vim && view.hasFocus;
    if (!focus) view.contentDOM.blur();
    park();
    current = id;
    view.setState(tab.state);
    view.dispatch({ effects: [...refresh(), base.reconfigure(baseUrl.of(tab.base))] });
    settle();
    previewLine = tab.top;
    requestAnimationFrame(() => scrollToLine(tab.top));
    if (showsPreview()) fillPreview(tab.top);
    if (focus && mode !== "preview") view.focus();
    sendInfo();
  },

  close(id) {
    tabs.delete(id);
    if (id === current) {
      clearTimeout(textTimer);
      textTimer = 0;
      current = null;
    }
  },

  /** The note got a file, or moved: relative links resolve from there. */
  setBase(id, url) {
    const tab = tabs.get(id);
    if (!tab || tab.base === url) return;
    tab.base = url;
    if (id !== current) return;
    view.dispatch({ effects: base.reconfigure(baseUrl.of(url)) });
    if (showsPreview()) fillPreview(topLine());
  },

  /** New text from the file. Changes only the part that differs. */
  replace(id, text) {
    const tab = tabs.get(id);
    if (!tab) return;
    const old = (id === current ? view.state : tab.state).doc.toString();
    const next = text.replace(/\r\n?/g, "\n");
    if (old === next) return;
    let a = 0;
    const max = Math.min(old.length, next.length);
    while (a < max && old[a] === next[a]) a++;
    let b = 0;
    while (b < max - a && old[old.length - 1 - b] === next[next.length - 1 - b]) b++;
    const spec = {
      changes: { from: a, to: old.length - b, insert: next.slice(a, next.length - b) },
      annotations: [fromFile.of(true), Transaction.addToHistory.of(true)],
    };
    if (id === current) view.dispatch(spec);
    else tab.state = tab.state.update(spec).state;
  },

  setMode(next) {
    if (next === mode) return;
    const top = mode === "preview" ? previewLine : topLine();
    const wasLook = lookFor();
    mode = next;
    panes.dataset.mode = mode;
    if (lookFor() !== wasLook && current != null) {
      view.dispatch({ effects: look.reconfigure(lookFor()) });
      settle();
    }
    if (mode === "preview") view.contentDOM.blur();
    view.requestMeasure();
    // Heights are only known once the new look is laid out.
    requestAnimationFrame(() => {
      if (mode !== "preview") scrollToLine(top);
      if (showsPreview()) fillPreview(top);
      requestAnimationFrame(() => {
        if (mode !== "preview") scrollToLine(top);
      });
    });
  },

  run(name) {
    commands[name]?.(view);
    if (name !== "find") view.focus();
  },

  /** Puts text at the cursor, as after storing a picture. */
  insert(text) {
    view.dispatch(view.state.replaceSelection(text), { scrollIntoView: true, userEvent: "input" });
  },

  goto,
  focus: () => view.focus(),
  blur: () => view.contentDOM.blur(),

  /** The latest text and place, for when the app may be about to go. */
  flush() {
    if (current == null) return null;
    clearTimeout(textTimer);
    textTimer = 0;
    const s = snapshot();
    if (mode === "preview") s.top = previewLine;
    return s;
  },

  /** What to print: always in the light scheme. */
  print: () => ({
    html: toHtml(view.state.doc.toString()),
    theme: makeTheme(settings.palette, { ...settings, dark: false }),
    base: tabs.get(current)?.base ?? location.origin + "/doc/none/",
  }),
};

panes.dataset.mode = mode;
post("ready", {});
