// Formatting commands. Each is a function of the state that returns a
// transaction spec, so they can be tested without a view.
import { EditorSelection } from "@codemirror/state";

/** Wraps the selection, or the word at the cursor, or takes the marks off. */
export function wrap(state, pre, post = pre) {
  return state.changeByRange((range) => {
    let { from, to } = range;
    if (range.empty) {
      const word = state.wordAt(range.head);
      if (word) ({ from, to } = word);
    }
    const n = pre.length;
    const m = post.length;
    const { doc } = state;
    const start = Math.max(0, from - n);
    const wrapped =
      doc.sliceString(start, from) === pre &&
      doc.sliceString(to, to + m) === post &&
      // `*` around `**bold**` is another mark, not half of that one.
      !(n === 1 && doc.sliceString(start - 1, start) === pre && doc.sliceString(start - 2, start - 1) !== pre);
    if (wrapped) {
      return {
        changes: [{ from: start, to: from }, { from: to, to: to + m }],
        range: range.empty ? EditorSelection.cursor(range.head - n) : EditorSelection.range(from - n, to - n),
      };
    }
    return {
      changes: [{ from, insert: pre }, { from: to, insert: post }],
      range: range.empty ? EditorSelection.cursor(range.head + n) : EditorSelection.range(from + n, to + n),
    };
  });
}

export function link(state) {
  return state.changeByRange((range) => {
    const text = state.sliceDoc(range.from, range.to);
    const isUrl = /^https?:\/\/\S+$/.test(text);
    const insert = !text ? "[](https://)" : isUrl ? `[](${text})` : `[${text}]()`;
    const at = !text || isUrl ? 1 : text.length + 3;
    return {
      changes: { from: range.from, to: range.to, insert },
      range: EditorSelection.cursor(range.from + at),
    };
  });
}

function selectedLines(state) {
  const lines = [];
  for (const r of state.selection.ranges) {
    for (let n = state.doc.lineAt(r.from).number; n <= state.doc.lineAt(r.to).number; n++) {
      if (lines.at(-1)?.number !== n) lines.push(state.doc.line(n));
    }
  }
  return lines;
}

/** Applies `f(text, index)` to every selected line, keeping the selection. */
function mapLines(state, f, { skipBlank = false } = {}) {
  const lines = selectedLines(state);
  const changes = [];
  lines.forEach((line, i) => {
    if (skipBlank && lines.length > 1 && !line.text.trim()) return;
    const next = f(line.text, i);
    if (next === line.text) return;
    // Replace only the front that differs, so the cursor stays on its word.
    let tail = 0;
    const max = Math.min(next.length, line.text.length);
    while (tail < max && next[next.length - 1 - tail] === line.text[line.text.length - 1 - tail]) tail++;
    changes.push({ from: line.from, to: line.to - tail, insert: next.slice(0, next.length - tail) });
  });
  const set = state.changes(changes);
  return { changes: set, selection: state.selection.map(set, 1) };
}

/** Level 0 is a plain paragraph; the same level again removes it. */
export function heading(state, level) {
  return mapLines(state, (text) => {
    const [, hashes, rest] = /^(#{0,6})\s*(.*)$/s.exec(text);
    return level === 0 || hashes.length === level ? rest : `${"#".repeat(level)} ${rest}`;
  });
}

/** One button for every level: none, 1, 2, 3, none. */
export function cycleHeading(state) {
  const text = state.doc.lineAt(state.selection.main.head).text;
  const now = /^(#{1,6})\s/.exec(text)?.[1].length ?? 0;
  return heading(state, now >= 3 ? 0 : now + 1);
}

const ITEM = /^(\s*)(?:[-*+]\s+\[[ xX]\]\s+|[-*+]\s+|\d+[.)]\s+)?(.*)$/s;
const KINDS = {
  bullet: [/^\s*[-*+]\s+(?!\[[ xX]\]\s)/, () => "- "],
  number: [/^\s*\d+[.)]\s+/, (i) => `${i + 1}. `],
  task: [/^\s*[-*+]\s+\[[ xX]\]\s+/, () => "- [ ] "],
};

/** Turns lines into a list of that kind, or back into paragraphs. */
export function list(state, kind) {
  const [is, mark] = KINDS[kind];
  const lines = selectedLines(state).filter((l) => l.text.trim());
  const off = lines.length > 0 && lines.every((l) => is.test(l.text));
  let i = 0;
  return mapLines(
    state,
    (text) => {
      const [, indent, rest] = ITEM.exec(text);
      return off ? indent + rest : indent + mark(i++) + rest;
    },
    { skipBlank: true }
  );
}

export function quote(state) {
  const off = selectedLines(state).every((l) => /^\s{0,3}>/.test(l.text));
  return mapLines(state, (text) => (off ? text.replace(/^\s{0,3}>\s?/, "") : `> ${text}`));
}

export function codeBlock(state) {
  const { from, to } = state.selection.main;
  const a = state.doc.lineAt(from);
  const b = state.doc.lineAt(to);
  const body = state.sliceDoc(a.from, b.to);
  const fence = "`".repeat(Math.max(3, ...[...body.matchAll(/`+/g)].map((m) => m[0].length + 1)));
  return {
    changes: { from: a.from, to: b.to, insert: `${fence}\n${body}\n${fence}` },
    // After the fence, where the language goes.
    selection: { anchor: a.from + fence.length },
  };
}

/** Ticks or unticks the task on a 1-based line; null if it has none. */
export function toggleTask(state, number) {
  if (number < 1 || number > state.doc.lines) return null;
  const line = state.doc.line(number);
  const m = /^((?:\s|>)*(?:[-*+]|\d+[.)])\s+\[)([ xX])\]/.exec(line.text);
  if (!m) return null;
  const at = line.from + m[1].length;
  return { changes: { from: at, to: at + 1, insert: m[2] === " " ? "x" : " " } };
}
