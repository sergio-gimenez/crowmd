import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { parsePalettes } from "../palettes.mjs";
import { alertOf, countWords, drawnBlocks, frontMatterEnd, outline } from "../src/analysis.js";
import * as format from "../src/format.js";
import { createRenderer, highlight } from "../src/html.js";
import { linkAt } from "../src/links.js";
import { markdownLanguage } from "../src/syntax.js";
import { makeTheme, ROLES } from "../src/theme.js";

const root = new URL("../../../", import.meta.url);

/** A state from text where `|` is the cursor, or `<…>` the selection with `sel`. */
function state(text, sel) {
  let anchor = 0;
  let head = 0;
  if (sel) {
    anchor = text.indexOf(sel);
    head = anchor + sel.length;
  } else if (text.includes("|")) {
    anchor = head = text.indexOf("|");
    text = text.replace("|", "");
  }
  const s = EditorState.create({ doc: text, selection: { anchor, head }, extensions: markdownLanguage() });
  ensureSyntaxTree(s, s.doc.length, 5000);
  return s;
}
const after = (s, spec) => s.update(spec).state;
const text = (s, spec) => after(s, spec).doc.toString();
const nodes = (s) => {
  const out = [];
  ensureSyntaxTree(s, s.doc.length, 5000).iterate({ enter: (n) => void out.push([n.name, s.sliceDoc(n.from, n.to)]) });
  return out;
};
const html = createRenderer();

test("color schemes come from the desktop's palette.rs", async () => {
  const list = parsePalettes(await readFile(new URL("src/palette.rs", root), "utf8"));
  assert.deepEqual(list.map((p) => p.id), ["adwaita", "catppuccin", "rose-pine", "tokyo-night", "gruvbox", "solarized"]);
  for (const p of list) {
    for (const dark of [true, false]) {
      const t = makeTheme(p, { dark, accent: "#1c71d8", serif: true });
      for (const [k, v] of Object.entries(t.vars)) assert.match(v, /^(#[0-9a-f]{6}|rgba\(.+\)|".+")$/, `${p.id} ${k}`);
      for (const r of ROLES) assert.ok(t.vars[`--tk-${r}`]);
    }
  }
  assert.equal(makeTheme(list[0], { dark: true, accent: "#123456" }).vars["--accent"], "#123456");
});

test("math is parsed, prices are not", () => {
  const names = (s) => nodes(state(s)).filter(([n]) => /Math/.test(n)).map(([, t]) => t);
  assert.deepEqual(names("so $a^2$ and $$b$$ here"), ["$a^2$", "$$b$$"]);
  assert.deepEqual(names("$5 and $10"), []);
  assert.deepEqual(names("a \\$x$ b"), []);
  assert.deepEqual(names("$$\n\\frac{1}{2}\n$$"), ["$$\n\\frac{1}{2}\n$$"]);
  assert.deepEqual(names("`$a$`"), []);
  assert.deepEqual(names("$$ alone"), []);
});

test("marks and strikethrough", () => {
  const got = nodes(state("a ==b== and ~~c~~, 1 == 2")).map(([n]) => n);
  assert.equal(got.filter((n) => n === "Mark").length, 1);
  assert.equal(got.filter((n) => n === "Strikethrough").length, 1);
});

test("blocks that Write mode draws", () => {
  const src = "# T\n\n$$\nx\n$$\n\n```mermaid\ngraph TD\n```\n\n![a](b.png)\n\ntext ![c](d.png)\n\n```js\n1\n```\n";
  const blocks = drawnBlocks(state(src));
  assert.deepEqual(blocks.map((b) => [b.kind, b.src]), [["math", "x"], ["mermaid", "graph TD"], ["image", "b.png"]]);
  for (const b of blocks) assert.ok(b.edit >= b.from && b.edit <= b.to);
});

test("an unclosed diagram stays text", () => {
  assert.deepEqual(drawnBlocks(state("```mermaid\ngraph TD\n")), []);
});

test("front matter needs both ends", () => {
  assert.equal(frontMatterEnd(state("---\ntitle: x\n---\n# A").doc), 16);
  assert.equal(frontMatterEnd(state("---\n\n# A").doc), 0);
});

test("outline", () => {
  const s = state("---\nt: 1\n---\n\n# One **two** `x`\n\nText\n\nSub\n---\n\n### [Link](http://a.b) #\n\n```\n# no\n```\n");
  assert.deepEqual(outline(s), [
    { level: 1, text: "One two x", line: 5 },
    { level: 2, text: "Sub", line: 9 },
    { level: 3, text: "Link", line: 12 },
  ]);
});

test("words", () => {
  assert.equal(countWords("---\na: b\n---\n# One two\n\n- three\n\n```js\nnot these\n```\n\nfour [five](http://x.y)"), 5);
  assert.equal(countWords(""), 0);
});

test("bold and italic go on and off", () => {
  assert.equal(text(state("one t|wo"), format.wrap(state("one t|wo"), "**")), "one **two**");
  const bold = state("one **t|wo**");
  assert.equal(text(bold, format.wrap(bold, "**")), "one two");
  assert.equal(text(bold, format.wrap(bold, "*")), "one ***two***");
  const both = state("***t|wo***");
  assert.equal(text(both, format.wrap(both, "*")), "**two**");
  const empty = state("a |");
  const next = after(empty, format.wrap(empty, "`"));
  assert.equal(next.doc.toString(), "a ``");
  assert.equal(next.selection.main.head, 3);
  const sel = state("one two", "two");
  assert.deepEqual([after(sel, format.wrap(sel, "**")).selection.main.from, after(sel, format.wrap(sel, "**")).selection.main.to], [6, 9]);
});

test("links", () => {
  const word = state("see docs", "docs");
  assert.equal(text(word, format.link(word)), "see [docs]()");
  const url = state("https://a.b", "https://a.b");
  assert.equal(text(url, format.link(url)), "[](https://a.b)");
  assert.equal(linkAt(state("see [a](https://x.y/z) b"), 6)?.url, "https://x.y/z");
  assert.equal(linkAt(state("see <https://x.y> b"), 8)?.url, "https://x.y");
  assert.equal(linkAt(state("a [word] b"), 5), null);
  assert.equal(linkAt(state("see [a](https://x.y/z) b"), 24), null);
});

test("headings cycle and keep the cursor", () => {
  let s = state("Ti|tle");
  const seen = [];
  for (let i = 0; i < 4; i++) {
    s = after(s, format.cycleHeading(s));
    seen.push(s.doc.toString());
  }
  assert.deepEqual(seen, ["# Title", "## Title", "### Title", "Title"]);
  assert.equal(s.selection.main.head, 2);
});

test("lists", () => {
  const s = state("a\n\nb", "a\n\nb");
  assert.equal(text(s, format.list(s, "number")), "1. a\n\n2. b");
  const bullets = after(s, format.list(s, "bullet"));
  assert.equal(bullets.doc.toString(), "- a\n\n- b");
  const tasks = after(bullets, format.list(bullets, "task"));
  assert.equal(tasks.doc.toString(), "- [ ] a\n\n- [ ] b");
  assert.equal(text(tasks, format.list(tasks, "task")), "a\n\nb");
  const blank = state("|");
  const item = after(blank, format.list(blank, "task"));
  assert.equal(item.doc.toString(), "- [ ] ");
  assert.equal(item.selection.main.head, 6);
});

test("quotes, code and tasks", () => {
  const s = state("a\nb", "a\nb");
  const q = after(s, format.quote(s));
  assert.equal(q.doc.toString(), "> a\n> b");
  assert.equal(text(q, format.quote(q)), "a\nb");
  assert.equal(text(s, format.codeBlock(s)), "```\na\nb\n```");
  const t = state("x\n> 1. [x] a");
  assert.equal(text(t, format.toggleTask(t, 2)), "x\n> 1. [ ] a");
  assert.equal(format.toggleTask(t, 1), null);
  assert.equal(format.toggleTask(t, 99), null);
});

test("preview keeps source positions", () => {
  const out = html("---\na: 1\n---\n\n# Hi\n\npara\ntwo\n\n- a\n- b\n");
  assert.match(out, /<h1 data-sourcepos="5:1-5:1" id="hi">|<h1 id="hi" data-sourcepos="5:1-5:1">/);
  assert.match(out, /<p data-sourcepos="7:1-8:1">/);
  assert.match(out, /<li data-sourcepos="11:1-11:1">/);
  assert.doesNotMatch(out, /a: 1/);
});

test("preview math, diagrams, tasks and alerts", () => {
  const out = html("$a<b$ costs $5\n\n$$\nx\n$$\n\n```mermaid\na-->b\n```\n\n- [x] done\n- [ ] todo\n\n> [!NOTE]\n> Hi **you**\n");
  assert.match(out, /<span data-math-style="inline">a&lt;b<\/span> costs \$5/);
  assert.match(out, /<span data-math-style="display">\nx\n<\/span>/);
  assert.match(out, /<div class="mermaid-block" data-sourcepos="7:1-9:1" data-src="a--&gt;b\n"><\/div>/);
  assert.match(out, /class="task-list-item"[^>]*><input type="checkbox" class="task-list-item-checkbox" checked="" disabled=""> done/);
  assert.match(out, /<div [^>]*class="markdown-alert markdown-alert-note"[^>]*>\n<p class="markdown-alert-title">Note<\/p>\n<p[^>]*>Hi <strong>you<\/strong>/);
});

test("preview blocks what could run or leave", () => {
  const out = html('<script>alert(1)</script>\n\nx <iframe src="//a"></iframe>\n\n[a](javascript:alert(1)) [b](data:text/html,x)\n\n<b>ok</b>');
  assert.doesNotMatch(out, /<script|<iframe|href="(javascript|data)/i);
  assert.match(out, /<b>ok<\/b>/);
});

test("preview extras", () => {
  assert.match(html(":tada: ==hot== see notes.md, https://a.b"), /🎉 <mark>hot<\/mark> see notes\.md, <a href="https:\/\/a\.b">/);
  assert.match(html("a[^1]\n\n[^1]: note"), /<sup class="footnote-ref"><a href="#fn1" id="fnref1">1<\/a><\/sup>/);
});

test("code is highlighted once its language has loaded", async () => {
  await new Promise((resolve) => {
    if (highlight("let x = 1", "js", resolve).includes("tk-")) resolve();
  });
  assert.match(highlight("let x = 1", "js"), /<span class="tk-keyword">let<\/span>/);
  assert.equal(highlight("a < b", "nope"), "a &lt; b");
});

test("alerts", () => {
  assert.equal(alertOf("> [!TIP]"), "tip");
  assert.equal(alertOf("> [!TIP] more"), null);
});
