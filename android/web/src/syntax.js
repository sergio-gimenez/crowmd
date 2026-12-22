// The Markdown the editor understands: GitHub's, plus math and ==marks==,
// with the code languages loaded when a note first uses them.
import { commonmarkLanguage, markdown } from "@codemirror/lang-markdown";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { styleTags, Tag, tagHighlighter, tags as t } from "@lezer/highlight";
import { GFM } from "@lezer/markdown";

const DOLLAR = 36;
const BACKSLASH = 92;
const space = (c) => c === 32 || c === 9 || c === 10 || c === 13;
const digit = (c) => c >= 48 && c <= 57;

/** End of the formula that opens at `pos`, or -1. Same rules as GitHub's. */
export function mathEnd(char, pos, end, n) {
  if (n === 1 && (space(char(pos + 1)) || pos + 1 >= end)) return -1;
  for (let i = pos + n; i < end; i++) {
    const c = char(i);
    if (c === BACKSLASH) {
      i++;
    } else if (c === DOLLAR) {
      if (n === 2) {
        if (char(i + 1) === DOLLAR && i > pos + 2) return i + 2;
      } else if (!space(char(i - 1)) && !digit(char(i + 1))) {
        return i > pos + 1 ? i + 1 : -1;
      }
    }
  }
  return -1;
}

const markTag = Tag.define();
export const mathTag = Tag.define();

const MarkDelim = { resolve: "Mark", mark: "MarkMark" };

const extras = {
  defineNodes: ["InlineMath", "DisplayMath", "Mark", "MarkMark"],
  parseInline: [
    {
      name: "Math",
      before: "Escape",
      parse(cx, next, pos) {
        if (next !== DOLLAR) return -1;
        const n = cx.char(pos + 1) === DOLLAR ? 2 : 1;
        const end = mathEnd((i) => cx.char(i), pos, cx.end, n);
        // An unmatched $$ is plain text, not the start of a $…$.
        if (end < 0) return n === 2 ? cx.addElement(cx.elt("Text", pos, pos + 2)) : -1;
        return cx.addElement(cx.elt(n === 2 ? "DisplayMath" : "InlineMath", pos, end));
      },
    },
    {
      name: "Mark",
      after: "Emphasis",
      parse(cx, next, pos) {
        if (next !== 61 || cx.char(pos + 1) !== 61 || cx.char(pos + 2) === 61) return -1;
        const before = cx.slice(pos - 1, pos);
        const after = cx.slice(pos + 2, pos + 3);
        return cx.addDelimiter(MarkDelim, pos, pos + 2, !/^\s?$/.test(after), !/^\s?$/.test(before));
      },
    },
  ],
  props: [
    styleTags({
      "InlineMath DisplayMath": mathTag,
      "Mark/...": markTag,
      MarkMark: t.processingInstruction,
    }),
  ],
};
// "Text" is only a stand-in for nothing special.
extras.defineNodes.push("Text");

export const markdownLanguage = () =>
  markdown({
    base: commonmarkLanguage,
    codeLanguages: languages,
    extensions: [GFM, extras],
    completeHTMLTags: false,
  });

/** One set of classes for the editor and the preview: the desktop's roles. */
export const codeHighlighter = tagHighlighter([
  { tag: [t.comment, t.docComment], class: "tk-comment" },
  { tag: [t.keyword, t.modifier, t.self], class: "tk-keyword" },
  { tag: [t.string, t.docString, t.character, t.attributeValue], class: "tk-string" },
  { tag: [t.number, t.unit, t.color], class: "tk-number" },
  { tag: [t.bool, t.null, t.atom, t.constant(t.variableName), t.standard(t.variableName)], class: "tk-constant" },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.function(t.definition(t.variableName)), t.macroName], class: "tk-function" },
  { tag: [t.typeName, t.className, t.namespace], class: "tk-type" },
  { tag: t.operator, class: "tk-operator" },
  { tag: [t.punctuation, t.bracket], class: "tk-punct" },
  { tag: [t.tagName, t.angleBracket], class: "tk-tag" },
  { tag: [t.attributeName, t.annotation, t.meta], class: "tk-attribute" },
  { tag: [t.propertyName, t.labelName], class: "tk-property" },
  // Markdown's own marks, which would count as "meta".
  { tag: t.processingInstruction, class: "tk-plain" },
  { tag: t.regexp, class: "tk-regex" },
  { tag: t.inserted, class: "tk-inserted" },
  { tag: t.deleted, class: "tk-deleted" },
]);

export const markdownHighlighter = tagHighlighter([
  { tag: t.strong, class: "md-strong" },
  { tag: t.emphasis, class: "md-emph" },
  { tag: t.strikethrough, class: "md-strike" },
  { tag: t.processingInstruction, class: "md-mark" },
  { tag: t.contentSeparator, class: "md-mark" },
  { tag: mathTag, class: "md-math" },
  { tag: markTag, class: "md-highlight" },
]);

/** The language of a fenced block, by its tag. */
export function languageFor(info) {
  const name = (info || "").trim().split(/\s+/)[0];
  return name ? LanguageDescription.matchLanguageName(languages, name, true) : null;
}
