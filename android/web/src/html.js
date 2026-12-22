// Markdown to HTML for the preview, in the shape the desktop's comrak gives
// it, so preview.js and preview.css work on both: source positions on every
// block, math as [data-math-style], diagrams as .mermaid-block.
import { highlightCode } from "@lezer/highlight";
import MarkdownIt from "markdown-it";
import deflist from "markdown-it-deflist";
import { full as emoji } from "markdown-it-emoji";
import footnote from "markdown-it-footnote";
import mark from "markdown-it-mark";
import { ALERTS } from "./analysis.js";
import { codeHighlighter, languageFor, mathEnd } from "./syntax.js";

// GitHub's tagfilter: these stay text.
const BLOCKED = /<(?=\/?(?:title|textarea|style|xmp|iframe|noembed|noframes|script|plaintext)(?:[\s/>]|$))/gi;

const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Code as spans of `tk-…` classes. Calls `later` if its language is still loading. */
export function highlight(code, info, later) {
  const lang = languageFor(info);
  if (!lang) return escape(code);
  if (!lang.support) {
    if (later) lang.load().then(later, () => {});
    return escape(code);
  }
  let out = "";
  highlightCode(
    code,
    lang.support.language.parser.parse(code),
    codeHighlighter,
    (text, classes) => (out += classes ? `<span class="${classes}">${escape(text)}</span>` : escape(text)),
    () => (out += "\n")
  );
  return out;
}

function math(md) {
  md.inline.ruler.before("escape", "math", (state, silent) => {
    const { src, pos, posMax } = state;
    if (src.charCodeAt(pos) !== 36) return false;
    const n = src.charCodeAt(pos + 1) === 36 ? 2 : 1;
    const end = mathEnd((i) => (i < posMax ? src.charCodeAt(i) : -1), pos, posMax, n);
    if (end < 0) {
      if (n === 1) return false;
      if (!silent) state.pending += "$$";
      state.pos += 2;
      return true;
    }
    if (!silent) {
      const token = state.push("math", "span", 0);
      token.content = src.slice(pos + n, end - n);
      token.meta = { display: n === 2 };
    }
    state.pos = end;
    return true;
  });
  md.renderer.rules.math = (tokens, i) => {
    const { content, meta } = tokens[i];
    return `<span data-math-style="${meta.display ? "display" : "inline"}">${escape(content)}</span>`;
  };
}

/** `- [ ]` items and `> [!NOTE]` quotes. */
function github(md) {
  md.core.ruler.after("inline", "github", (state) => {
    const { tokens } = state;
    for (let i = 0; i < tokens.length; i++) {
      const token = tokens[i];
      if (token.type === "inline" && tokens[i - 2]?.type === "list_item_open") {
        const m = /^\[([ xX])\](?:\s+|$)/.exec(token.content);
        const text = token.children[0];
        if (!m || text?.type !== "text" || !/^\[[ xX]\]/.test(text.content)) continue;
        tokens[i - 2].attrJoin("class", "task-list-item");
        text.content = text.content.slice(3).trimStart();
        const box = new state.Token("html_inline", "", 0);
        const on = m[1] === " " ? "" : ' checked=""';
        box.content = `<input type="checkbox" class="task-list-item-checkbox"${on} disabled=""> `;
        token.children.unshift(box);
      } else if (token.type === "blockquote_open" && tokens[i + 2]?.type === "inline") {
        const inline = tokens[i + 2];
        const m = /^\[!(\w+)\][ \t]*(?:\n|$)/.exec(inline.content);
        const kind = m?.[1].toLowerCase();
        if (!ALERTS.includes(kind)) continue;
        let depth = 0;
        const close = tokens.findIndex((t, j) => {
          if (j < i) return false;
          if (t.type === "blockquote_open") depth++;
          return t.type === "blockquote_close" && --depth === 0;
        });
        token.tag = tokens[close].tag = "div";
        token.attrJoin("class", `markdown-alert markdown-alert-${kind}`);
        const title = new state.Token("html_block", "", 0);
        title.content = `<p class="markdown-alert-title">${kind[0].toUpperCase()}${kind.slice(1)}</p>\n`;
        // The rest of the first paragraph, or nothing if that was all of it.
        const breakAt = inline.children.findIndex((t) => t.type === "softbreak" || t.type === "hardbreak");
        if (breakAt < 0) {
          tokens.splice(i + 1, 3, title);
        } else {
          inline.children.splice(0, breakAt + 1);
          tokens.splice(i + 1, 0, title);
        }
      }
    }
  });
}

function slugs(md) {
  md.core.ruler.push("slugs", (state) => {
    const used = new Map();
    state.tokens.forEach((token, i) => {
      if (token.type !== "heading_open") return;
      const text = (state.tokens[i + 1].children || [])
        .filter((t) => t.type === "text" || t.type === "code_inline" || t.type === "emoji")
        .map((t) => t.content)
        .join("");
      const slug = text.trim().toLowerCase().replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, "").replace(/\s/g, "-");
      const n = used.get(slug) ?? 0;
      used.set(slug, n + 1);
      token.attrSet("id", n ? `${slug}-${n}` : slug);
    });
  });
}

/** data-sourcepos="line:1-line:1", counted from 1, last line included. */
function positions(md) {
  md.core.ruler.push("positions", (state) => {
    const lines = state.src.split("\n");
    for (const token of state.tokens) {
      if (!token.map || token.nesting < 0 || token.type === "inline") continue;
      const [start, end] = token.map;
      let last = Math.max(end, start + 1);
      while (last > start + 1 && !lines[last - 1]?.trim()) last--;
      token.attrSet("data-sourcepos", `${start + 1}:1-${last}:1`);
    }
  });
}

export function createRenderer(later) {
  const md = new MarkdownIt({ html: true, linkify: true });
  // Without this "notes.md" is a link to a site in Moldova.
  md.linkify.set({ fuzzyLink: false, fuzzyEmail: true });
  md.validateLink = (url) => !/^\s*(?:javascript|vbscript|data(?!:image\/(?:png|gif|jpeg|webp|avif);)):?/i.test(url);
  md.use(footnote).use(deflist).use(mark).use(emoji, { shortcuts: {} }).use(math).use(github).use(slugs).use(positions);

  const filtered = (tokens, i) => tokens[i].content.replace(BLOCKED, "&lt;");
  md.renderer.rules.html_block = filtered;
  md.renderer.rules.html_inline = filtered;

  md.renderer.rules.footnote_caption = (tokens, i) => {
    const { id, subId } = tokens[i].meta;
    return subId > 0 ? `${id + 1}:${subId}` : String(id + 1);
  };
  md.renderer.rules.footnote_block_open = () => '<section class="footnotes">\n<ol>\n';

  const code = (self, token, info) => {
    const lang = info.trim().split(/\s+/)[0];
    const pos = self.renderAttrs({ attrs: token.attrs?.filter(([k]) => k === "data-sourcepos") });
    if (lang === "mermaid") return `<div class="mermaid-block"${pos} data-src="${escape(token.content)}"></div>\n`;
    if (lang === "math") {
      return `<pre${pos}><code class="language-math" data-math-style="display">${escape(token.content)}</code></pre>\n`;
    }
    const c = lang ? ` class="language-${escape(lang)}"` : "";
    return `<pre${pos}><code${c}>${highlight(token.content, lang, later)}</code></pre>\n`;
  };
  md.renderer.rules.fence = (tokens, i, o, env, self) => code(self, tokens[i], tokens[i].info);
  md.renderer.rules.code_block = (tokens, i, o, env, self) => code(self, tokens[i], "");

  return (src) => {
    // Front matter becomes blank lines, so the line numbers still hold.
    const body = src
      .replace(/\r\n?/g, "\n")
      .replace(/^---[ \t]*\n(?:[\s\S]*?\n)??---[ \t]*(?=\n|$)/, (m) => "\n".repeat(m.split("\n").length - 1));
    return md.render(body);
  };
}
