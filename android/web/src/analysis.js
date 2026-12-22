// What the editor needs to know about a document beyond its syntax tree.
import { syntaxTree } from "@codemirror/language";

export const ALERTS = ["note", "tip", "important", "warning", "caution"];
const ALERT = /^\s{0,3}>\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*$/i;

/** End offset of the `---` front matter at the top, or 0. */
export function frontMatterEnd(doc) {
  if (doc.lines < 2 || doc.line(1).text.trimEnd() !== "---") return 0;
  const last = Math.min(doc.lines, 400);
  for (let n = 2; n <= last; n++) {
    const line = doc.line(n);
    if (line.text.trimEnd() === "---") return line.to;
  }
  return 0;
}

export function alertOf(lineText) {
  const m = ALERT.exec(lineText);
  return m ? m[1].toLowerCase() : null;
}

/** `$$…$$` or `$…$` without its dollars. */
export const texOf = (src) => {
  const n = src.startsWith("$$") ? 2 : 1;
  return src.slice(n, -n).trim();
};

/** Destination of a Link, Image, Autolink or bare URL node. */
export function linkUrl(node, doc) {
  const url = node.name === "URL" ? node : node.getChild("URL");
  if (!url) return null;
  let text = doc.sliceString(url.from, url.to);
  if (text.startsWith("<") && text.endsWith(">")) text = text.slice(1, -1);
  if (/^www\./i.test(text)) return "http://" + text;
  if (/^[^\s:/@]+@[^\s@]+$/.test(text)) return "mailto:" + text;
  return text;
}

/**
 * Blocks that Write mode draws in place of their source: display math,
 * diagrams, and pictures alone on their line. Always whole lines.
 */
export function drawnBlocks(state, tree = syntaxTree(state)) {
  const { doc } = state;
  const front = frontMatterEnd(doc);
  const out = [];
  const wholeLines = (from, to) => {
    const a = doc.lineAt(from);
    const b = doc.lineAt(to);
    const alone = !doc.sliceString(a.from, from).trim() && !doc.sliceString(to, b.to).trim();
    return alone ? { from: a.from, to: b.to } : null;
  };
  tree.iterate({
    enter(node) {
      if (node.to <= front && node.name !== "Document") return false;
      switch (node.name) {
        case "FencedCode": {
          const info = node.node.getChild("CodeInfo");
          const lang = info ? doc.sliceString(info.from, info.to).trim().split(/\s+/)[0].toLowerCase() : "";
          const first = doc.lineAt(node.from);
          const last = doc.lineAt(node.to);
          const closed = last.number > first.number && /^\s*(`{3,}|~{3,})\s*$/.test(last.text);
          // Inside quotes and lists the lines have marks of their own.
          if ((lang === "mermaid" || lang === "math") && closed && first.from === node.from) {
            const src = last.number > first.number + 1 ? doc.sliceString(first.to + 1, last.from - 1) : "";
            if (src.trim()) out.push({ kind: lang, from: first.from, to: last.to, src, edit: first.to + 1 });
          }
          return false;
        }
        case "DisplayMath": {
          const at = wholeLines(node.from, node.to);
          const tex = texOf(doc.sliceString(node.from, node.to));
          if (at && tex) out.push({ kind: "math", ...at, src: tex, edit: node.from + 2 });
          return false;
        }
        case "Image": {
          const at = wholeLines(node.from, node.to);
          const url = linkUrl(node.node, doc);
          if (at && url) out.push({ kind: "image", ...at, src: url, edit: node.to });
          return false;
        }
        case "Table":
        case "HTMLBlock":
        case "CodeBlock":
          return false;
      }
    },
  });
  return out;
}

const HEADING = /^(?:ATX|Setext)Heading(\d)$/;

/** Plain text of a heading: marks and link targets left out. */
function headingText(node, doc) {
  const cut = [];
  node.cursor().iterate((n) => {
    if (/Mark$|^URL$|^LinkTitle$|^LinkLabel$/.test(n.name)) cut.push([n.from, n.to]);
  });
  let text = "";
  let at = node.from;
  for (const [from, to] of cut) {
    if (from > at) text += doc.sliceString(at, from);
    at = Math.max(at, to);
  }
  return (text + doc.sliceString(at, node.to)).replace(/\s+/g, " ").trim();
}

export function outline(state, tree = syntaxTree(state)) {
  const { doc } = state;
  const front = frontMatterEnd(doc);
  const out = [];
  tree.iterate({
    enter(node) {
      const m = HEADING.exec(node.name);
      if (m) {
        if (node.from >= front) {
          out.push({ level: +m[1], text: headingText(node.node, doc), line: doc.lineAt(node.from).number });
        }
        return false;
      }
      return !/^(Paragraph|FencedCode|CodeBlock|Table|HTMLBlock)$/.test(node.name);
    },
  });
  return out;
}

/** Words of prose: code blocks, front matter and link targets don't count. */
export function countWords(text) {
  const prose = text
    .replace(/^---\n[\s\S]*?\n---(?:\n|$)/, "")
    .replace(/^ {0,3}(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\1[`~]*[ \t]*$|$(?![\s\S]))/gm, "")
    .replace(/\]\([^)\n]*\)/g, "]");
  let n = 0;
  for (const w of prose.split(/\s+/)) if (/[\p{L}\p{N}]/u.test(w)) n++;
  return n;
}
