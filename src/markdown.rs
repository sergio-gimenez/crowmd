//! Markdown analysis for the editor (precise byte ranges from pulldown-cmark)
//! and HTML rendering for the preview (comrak, with source positions so the
//! two panes can scroll together).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

use comrak::adapters::{CodefenceRendererAdapter, SyntaxHighlighterAdapter};
use comrak::nodes::Sourcepos;
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

use crate::highlight;
use crate::palette::Role;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl Alert {
    fn from_kind(k: BlockQuoteKind) -> Self {
        match k {
            BlockQuoteKind::Note => Alert::Note,
            BlockQuoteKind::Tip => Alert::Tip,
            BlockQuoteKind::Important => Alert::Important,
            BlockQuoteKind::Warning => Alert::Warning,
            BlockQuoteKind::Caution => Alert::Caution,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Style {
    H(u8),
    Strong,
    Emph,
    Strike,
    Code,
    Link,
    Url,
    Image,
    ListMarker,
    Task,
    TaskDone,
    Done,
    Math,
    Html,
    Table,
    Meta,
    Footnote,
    Rule,
    Fence,
    CodeBlock,
    Tok(Role),
    Marker,
    AlertLabel(Alert),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

/// Markup that the Write mode hides unless the cursor is on `lines`.
#[derive(Clone, Debug, PartialEq)]
pub struct Conceal {
    pub range: Range<usize>,
    pub lines: (usize, usize),
    /// 0: hidden. Otherwise the range is kept as a sized, invisible slot
    /// that a rendering is drawn over; the editor owns the numbering.
    pub slot: u32,
}

/// `$…$` math inside a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineMath {
    /// The whole `$…$`, delimiters included.
    pub range: Range<usize>,
    pub tex: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Code { lang: String, fenced: bool },
    Quote(Option<Alert>),
    Rule,
    Image { src: String },
    Math { tex: String },
    Table,
    Front,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub lines: (usize, usize),
    /// For fenced code: the code itself, without the fences.
    pub content: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkRef {
    pub range: Range<usize>,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub marker: Range<usize>,
    pub checked: bool,
}

#[derive(Default, Debug)]
pub struct Doc {
    pub spans: Vec<Span>,
    pub conceals: Vec<Conceal>,
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    pub links: Vec<LinkRef>,
    pub tasks: Vec<Task>,
    pub inline_math: Vec<InlineMath>,
    pub words: usize,
    pub line_starts: Vec<usize>,
}

impl Doc {
    pub fn line_of(&self, byte: usize) -> usize {
        self.line_starts.partition_point(|&s| s <= byte).saturating_sub(1)
    }
}

fn line_starts(src: &str) -> Vec<usize> {
    let mut v = vec![0];
    v.extend(src.match_indices('\n').map(|(i, _)| i + 1));
    v
}

struct Ctx<'a> {
    src: &'a str,
    doc: Doc,
}

impl Ctx<'_> {
    fn line_start(&self, l: usize) -> usize {
        self.doc.line_starts.get(l).copied().unwrap_or(self.src.len())
    }
    /// End of line `l`, excluding the line break.
    fn line_end(&self, l: usize) -> usize {
        let next = self.doc.line_starts.get(l + 1).copied().unwrap_or(self.src.len());
        let s = &self.src[self.line_start(l)..next];
        self.line_start(l) + s.trim_end_matches(['\n', '\r']).len()
    }
    fn lines_of(&self, r: &Range<usize>) -> (usize, usize) {
        let a = self.doc.line_of(r.start);
        let b = self.doc.line_of(r.end.saturating_sub(1).max(r.start));
        (a, b)
    }
    fn span(&mut self, range: Range<usize>, style: Style) {
        if range.start < range.end {
            self.doc.spans.push(Span { range, style });
        }
    }
    fn marker(&mut self, range: Range<usize>, lines: (usize, usize)) {
        if range.start < range.end {
            self.doc.spans.push(Span { range: range.clone(), style: Style::Marker });
            self.doc.conceals.push(Conceal { range, lines, slot: 0 });
        }
    }
    /// Symmetric delimiters such as `**bold**`.
    fn delimited(&mut self, range: Range<usize>, n: usize, chars: &[u8], style: Style) {
        let b = self.src.as_bytes();
        let lines = self.lines_of(&range);
        self.span(range.clone(), style);
        if range.end - range.start < 2 * n {
            return;
        }
        let ok = (0..n).all(|i| chars.contains(&b[range.start + i]) && chars.contains(&b[range.end - 1 - i]));
        if ok {
            self.marker(range.start..range.start + n, lines);
            self.marker(range.end - n..range.end, lines);
        }
    }
}

pub fn analyze(src: &str) -> Doc {
    let mut cx = Ctx { src, doc: Doc { line_starts: line_starts(src), ..Default::default() } };
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;

    let mut heading: Option<(u8, usize, String)> = None;
    // (whole range, url, type, end of the last child event)
    let mut links: Vec<(Range<usize>, String, LinkType, usize)> = Vec::new();
    let mut images: Vec<String> = Vec::new();
    let mut quote_depth = 0usize;
    let mut in_code = false;
    let b = src.as_bytes();

    for (ev, range) in Parser::new_ext(src, opts).into_offset_iter() {
        if let Some(l) = links.last_mut() {
            if !matches!(ev, Event::End(TagEnd::Link)) {
                l.3 = l.3.max(range.end);
            }
        }
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                let lvl = level as u8;
                let lines = cx.lines_of(&range);
                cx.span(range.clone(), Style::H(lvl));
                let text = &src[range.clone()];
                let lead = text.len() - text.trim_start_matches(' ').len();
                if text[lead..].starts_with('#') {
                    let hashes = text[lead..].bytes().take_while(|&c| c == b'#').count();
                    let after = text[lead + hashes..]
                        .bytes()
                        .take_while(|&c| c == b' ' || c == b'\t')
                        .count();
                    let s = range.start + lead;
                    cx.marker(s..s + hashes + after, lines);
                } else if lines.1 > lines.0 {
                    // Setext underline: hide it together with the break before it.
                    let ul = cx.line_start(lines.1);
                    let end = cx.line_end(lines.1);
                    cx.marker(ul..end, lines);
                }
                heading = Some((lvl, lines.0, String::new()));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, line, text)) = heading.take() {
                    cx.doc.headings.push(Heading { level, text: text.trim().to_string(), line });
                }
            }
            Event::Text(t) => {
                if let Some(h) = heading.as_mut() {
                    h.2.push_str(&t);
                }
                if !in_code {
                    cx.doc.words += t.split_whitespace().count();
                }
            }
            Event::Code(t) => {
                if let Some(h) = heading.as_mut() {
                    h.2.push_str(&t);
                }
                cx.doc.words += t.split_whitespace().count();
                let text = &src[range.clone()];
                let n = text.bytes().take_while(|&c| c == b'`').count();
                let m = text.bytes().rev().take_while(|&c| c == b'`').count().min(n);
                cx.span(range.clone(), Style::Code);
                if n > 0 && text.len() >= n + m {
                    let lines = cx.lines_of(&range);
                    cx.marker(range.start..range.start + n, lines);
                    cx.marker(range.end - m..range.end, lines);
                }
            }
            Event::Start(Tag::Strong) => cx.delimited(range, 2, b"*_", Style::Strong),
            Event::Start(Tag::Emphasis) => cx.delimited(range, 1, b"*_", Style::Emph),
            Event::Start(Tag::Strikethrough) => {
                let n = src[range.clone()].bytes().take_while(|&c| c == b'~').count().clamp(1, 2);
                cx.delimited(range, n, b"~", Style::Strike)
            }
            Event::InlineMath(tex) => {
                let lines = cx.lines_of(&range);
                if lines.0 == lines.1 && !tex.trim().is_empty() {
                    cx.doc.inline_math.push(InlineMath { range: range.clone(), tex: tex.to_string(), line: lines.0 });
                }
                cx.span(range, Style::Math)
            }
            Event::DisplayMath(tex) => {
                let lines = cx.lines_of(&range);
                cx.span(range.clone(), Style::Math);
                let own_line = src[cx.line_start(lines.0)..range.start].trim().is_empty()
                    && src[range.end..cx.line_end(lines.1).max(range.end)].trim().is_empty();
                if own_line {
                    cx.doc.blocks.push(Block {
                        kind: BlockKind::Math { tex: tex.to_string() },
                        lines,
                        content: range,
                    });
                }
            }
            Event::Start(Tag::Link { link_type, dest_url, .. }) => {
                links.push((range.clone(), dest_url.to_string(), link_type, range.start + 1));
            }
            Event::End(TagEnd::Link) => {
                let Some((r, url, kind, last)) = links.pop() else { continue };
                let lines = cx.lines_of(&r);
                match kind {
                    LinkType::Autolink | LinkType::Email if b.get(r.start) == Some(&b'<') => {
                        cx.span(r.start + 1..r.end - 1, Style::Link);
                        cx.marker(r.start..r.start + 1, lines);
                        cx.marker(r.end - 1..r.end, lines);
                    }
                    _ if b.get(r.start) == Some(&b'[') => {
                        let text_end = last.clamp(r.start + 1, r.end);
                        cx.span(r.start + 1..text_end, Style::Link);
                        cx.marker(r.start..r.start + 1, lines);
                        if text_end < r.end {
                            cx.span(text_end..r.end, Style::Url);
                            cx.doc.conceals.push(Conceal { range: text_end..r.end, lines, slot: 0 });
                            cx.doc.spans.push(Span { range: text_end..text_end + 1, style: Style::Marker });
                        }
                    }
                    _ => cx.span(r.clone(), Style::Link),
                }
                cx.doc.links.push(LinkRef { range: r, url });
            }
            Event::Start(Tag::Image { dest_url, .. }) => images.push(dest_url.to_string()),
            Event::End(TagEnd::Image) => {
                let src_url = images.pop().unwrap_or_default();
                let lines = cx.lines_of(&range);
                cx.span(range.clone(), Style::Image);
                cx.doc.conceals.push(Conceal { range: range.clone(), lines, slot: 0 });
                cx.doc.blocks.push(Block {
                    kind: BlockKind::Image { src: src_url },
                    lines: (lines.1, lines.1),
                    content: range,
                });
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code = true;
                let lines = cx.lines_of(&range);
                match kind {
                    CodeBlockKind::Fenced(info) => {
                        let lang = info.split_whitespace().next().unwrap_or("").to_string();
                        let open_text = &src[cx.line_start(lines.0)..cx.line_end(lines.0)];
                        let fence = open_text.trim_start().as_bytes().first().copied().unwrap_or(b'`');
                        let close_text = &src[cx.line_start(lines.1)..cx.line_end(lines.1)];
                        let closed = lines.1 > lines.0
                            && close_text.trim_start().bytes().take_while(|&c| c == fence).count() >= 3;
                        let content_start = cx.line_start(lines.0 + 1).min(range.end);
                        let content_end = if closed { cx.line_start(lines.1) } else { range.end };
                        let content = content_start..content_end.max(content_start);

                        // Fence lines keep their line break: in Write mode they
                        // shrink into the top and bottom edges of the code card.
                        let open = cx.line_start(lines.0)..cx.line_end(lines.0);
                        cx.span(open.clone(), Style::Fence);
                        cx.doc.conceals.push(Conceal { range: open, lines, slot: 0 });
                        if closed {
                            let close = cx.line_start(lines.1)..cx.line_end(lines.1);
                            cx.span(close.clone(), Style::Fence);
                            cx.doc.conceals.push(Conceal { range: close, lines, slot: 0 });
                        }
                        cx.span(content.clone(), Style::CodeBlock);
                        if lang != "mermaid" {
                            if let Some(toks) = highlight::tokens(&lang, &src[content.clone()]) {
                                for &(s, e, role) in toks.iter() {
                                    cx.span(content.start + s..content.start + e, Style::Tok(role));
                                }
                            }
                        }
                        cx.doc.blocks.push(Block { kind: BlockKind::Code { lang, fenced: true }, lines, content });
                    }
                    CodeBlockKind::Indented => {
                        cx.span(range.clone(), Style::CodeBlock);
                        cx.doc.blocks.push(Block {
                            kind: BlockKind::Code { lang: String::new(), fenced: false },
                            lines,
                            content: range,
                        });
                    }
                }
            }
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Start(Tag::BlockQuote(kind)) => {
                quote_depth += 1;
                if quote_depth > 1 {
                    continue;
                }
                let lines = cx.lines_of(&range);
                let alert = kind.map(Alert::from_kind);
                cx.doc.blocks.push(Block { kind: BlockKind::Quote(alert), lines, content: range.clone() });
                for l in lines.0..=lines.1 {
                    let s = cx.line_start(l);
                    let t = &b[s..cx.line_end(l)];
                    let mut i = 0;
                    while i < t.len() && t[i] == b' ' && i < 3 {
                        i += 1;
                    }
                    let lead = i;
                    while i < t.len() && t[i] == b'>' {
                        i += 1;
                        if i < t.len() && t[i] == b' ' {
                            i += 1;
                        }
                    }
                    if i > lead {
                        cx.marker(s + lead..s + i, (l, l));
                    }
                }
                if let Some(a) = alert {
                    let s = cx.line_start(lines.0);
                    let line = &src[s..cx.line_end(lines.0)];
                    if let (Some(o), Some(c)) = (line.find("[!"), line.find(']')) {
                        if c > o {
                            cx.span(s + o..s + c + 1, Style::AlertLabel(a));
                            cx.doc.conceals.push(Conceal { range: s + o..s + o + 2, lines, slot: 0 });
                            cx.doc.conceals.push(Conceal { range: s + c..s + c + 1, lines, slot: 0 });
                        }
                    }
                }
            }
            Event::End(TagEnd::BlockQuote(_)) => quote_depth = quote_depth.saturating_sub(1),
            Event::Start(Tag::Item) => {
                let t = &b[range.clone()];
                let lead = t.iter().take_while(|&&c| c == b' ').count();
                let rest = &t[lead..];
                let n = if matches!(rest.first(), Some(b'-' | b'*' | b'+')) {
                    1
                } else {
                    let d = rest.iter().take_while(|c| c.is_ascii_digit()).count();
                    if d > 0 && matches!(rest.get(d), Some(b'.' | b')')) {
                        d + 1
                    } else {
                        0
                    }
                };
                if n > 0 {
                    cx.span(range.start + lead..range.start + lead + n, Style::ListMarker);
                }
            }
            Event::TaskListMarker(checked) => {
                cx.span(range.clone(), if checked { Style::TaskDone } else { Style::Task });
                if checked {
                    let l = cx.doc.line_of(range.start);
                    let end = cx.line_end(l);
                    cx.span(range.end..end, Style::Done);
                }
                cx.doc.tasks.push(Task { marker: range, checked });
            }
            Event::Rule => {
                let l = cx.doc.line_of(range.start);
                let r = range.start..cx.line_end(l);
                cx.span(r.clone(), Style::Rule);
                cx.doc.conceals.push(Conceal { range: r.clone(), lines: (l, l), slot: 0 });
                cx.doc.blocks.push(Block { kind: BlockKind::Rule, lines: (l, l), content: r });
            }
            Event::Start(Tag::Table(_)) => {
                let lines = cx.lines_of(&range);
                cx.span(range.clone(), Style::Table);
                cx.doc.blocks.push(Block { kind: BlockKind::Table, lines, content: range });
            }
            Event::Start(Tag::MetadataBlock(_)) => {
                let lines = cx.lines_of(&range);
                cx.span(range.clone(), Style::Meta);
                cx.doc.blocks.push(Block { kind: BlockKind::Front, lines, content: range });
            }
            Event::Html(_) | Event::InlineHtml(_) if !in_code => cx.span(range, Style::Html),
            Event::FootnoteReference(_) => cx.span(range, Style::Footnote),
            Event::Start(Tag::FootnoteDefinition(_)) => {
                let t = &src[range.clone()];
                if let Some(c) = t.find("]:") {
                    cx.span(range.start..range.start + c + 2, Style::Footnote);
                }
            }
            _ => {}
        }
    }
    cx.doc
}

// ───────────────────────── preview HTML ─────────────────────────

fn attr_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    highlight::escape_html(s, &mut out);
    out
}

fn sourcepos_attr(sp: Option<Sourcepos>) -> String {
    match sp {
        Some(sp) => format!(
            " data-sourcepos=\"{}:{}-{}:{}\"",
            sp.start.line, sp.start.column, sp.end.line, sp.end.column
        ),
        None => String::new(),
    }
}

struct Mermaid;

impl CodefenceRendererAdapter for Mermaid {
    fn write(
        &self,
        output: &mut dyn fmt::Write,
        _lang: &str,
        _meta: &str,
        code: &str,
        sourcepos: Option<Sourcepos>,
    ) -> fmt::Result {
        write!(
            output,
            "<div class=\"mermaid-block\"{} data-src=\"{}\"></div>\n",
            sourcepos_attr(sourcepos),
            attr_escape(code)
        )
    }
}

struct Highlighter;

fn write_attrs(output: &mut dyn fmt::Write, attrs: &HashMap<&'static str, Cow<'_, str>>) -> fmt::Result {
    let mut keys: Vec<_> = attrs.keys().collect();
    keys.sort();
    for k in keys {
        write!(output, " {}=\"{}\"", k, attr_escape(&attrs[k]))?;
    }
    Ok(())
}

impl SyntaxHighlighterAdapter for Highlighter {
    fn write_highlighted(&self, output: &mut dyn fmt::Write, lang: Option<&str>, code: &str) -> fmt::Result {
        let lang = lang.and_then(|l| l.split_whitespace().next()).unwrap_or("");
        output.write_str(&highlight::html(lang, code))
    }
    fn write_pre_tag(&self, output: &mut dyn fmt::Write, attributes: HashMap<&'static str, Cow<'_, str>>) -> fmt::Result {
        output.write_str("<pre")?;
        write_attrs(output, &attributes)?;
        output.write_str(">")
    }
    fn write_code_tag(&self, output: &mut dyn fmt::Write, attributes: HashMap<&'static str, Cow<'_, str>>) -> fmt::Result {
        output.write_str("<code")?;
        write_attrs(output, &attributes)?;
        output.write_str(">")
    }
}

#[allow(deprecated)]
pub fn options() -> comrak::Options<'static> {
    let mut o = comrak::Options::default();
    let e = &mut o.extension;
    e.strikethrough = true;
    e.tagfilter = true;
    e.table = true;
    e.autolink = true;
    e.tasklist = true;
    e.header_id_prefix = Some(String::new());
    e.footnotes = true;
    e.description_lists = true;
    e.front_matter_delimiter = Some("---".into());
    e.alerts = true;
    e.math_dollars = true;
    e.math_code = true;
    e.shortcodes = true;
    e.highlight = true;
    o.parse.relaxed_tasklist_matching = true;
    o.render.r#unsafe = true;
    o.render.sourcepos = true;
    o.render.tasklist_classes = true;
    o
}

pub fn to_html(src: &str) -> String {
    let opts = options();
    let mermaid = Mermaid;
    let hl = Highlighter;
    let mut plugins = comrak::options::Plugins::default();
    if cfg!(feature = "mermaid") {
        plugins.render.codefence_renderers.insert("mermaid".into(), &mermaid);
    }
    plugins.render.codefence_syntax_highlighter = Some(&hl);
    comrak::markdown_to_html_with_plugins(src, &opts, &plugins)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn concealed<'a>(src: &'a str, d: &Doc) -> Vec<&'a str> {
        d.conceals.iter().map(|c| &src[c.range.clone()]).collect()
    }

    #[test]
    fn heading_and_emphasis_markers() {
        let src = "## Title **bold** and *it*\n";
        let d = analyze(src);
        assert!(d.spans.iter().any(|s| s.style == Style::H(2)));
        assert_eq!(concealed(src, &d), vec!["## ", "**", "**", "*", "*"]);
        assert_eq!(d.headings[0].text, "Title bold and it");
    }

    #[test]
    fn link_and_code() {
        let src = "see [the docs](https://x.org \"t\") and `code`\n";
        let d = analyze(src);
        let c = concealed(src, &d);
        assert!(c.contains(&"["));
        assert!(c.contains(&"](https://x.org \"t\")"));
        assert!(c.contains(&"`"));
        assert_eq!(d.links[0].url, "https://x.org");
        let link = d.spans.iter().find(|s| s.style == Style::Link).unwrap();
        assert_eq!(&src[link.range.clone()], "the docs");
    }

    #[test]
    fn fenced_code_blocks() {
        let src = "text\n\n```rust\nfn main() {}\n```\nafter\n";
        let d = analyze(src);
        let blk = d.blocks.iter().find(|b| matches!(b.kind, BlockKind::Code { .. })).unwrap();
        assert_eq!(blk.lines, (2, 4));
        assert_eq!(&src[blk.content.clone()], "fn main() {}\n");
        assert!(d.spans.iter().any(|s| s.style == Style::Tok(Role::Keyword) && &src[s.range.clone()] == "fn"));
        let c = concealed(src, &d);
        assert!(c.contains(&"```rust"));
        assert!(c.contains(&"```"));
    }

    #[test]
    fn tasks_quotes_math() {
        let src = "> [!NOTE]\n> hi\n\n- [x] done\n- [ ] todo\n\n$$\nx^2\n$$\n";
        let d = analyze(src);
        assert!(d.blocks.iter().any(|b| b.kind == BlockKind::Quote(Some(Alert::Note))));
        assert_eq!(d.tasks.len(), 2);
        assert!(d.tasks[0].checked);
        assert!(d.blocks.iter().any(|b| matches!(&b.kind, BlockKind::Math { tex } if tex.trim() == "x^2")));
    }

    #[test]
    fn preview_html_has_sourcepos_math_and_mermaid() {
        let html = to_html("# Hi\n\n$a^2$\n\n```mermaid\ngraph TD; A-->B\n```\n\n```rust\nlet x = 1;\n```\n");
        assert!(html.contains("data-sourcepos=\"1:1-1:4\""), "{html}");
        assert!(html.contains("data-math-style=\"inline\""), "{html}");
        assert_eq!(html.contains("class=\"mermaid-block\""), cfg!(feature = "mermaid"), "{html}");
        assert!(html.contains("tk-keyword"), "{html}");
    }

    #[test]
    fn alert_label_brackets_are_concealed() {
        let src = "> [!TIP]\n> Hello\n";
        let doc = analyze(src);
        let hidden: Vec<&str> = doc.conceals.iter().map(|c| &src[c.range.clone()]).collect();
        assert!(hidden.contains(&"[!"), "{hidden:?}");
        assert!(hidden.contains(&"]"), "{hidden:?}");
        assert!(doc.spans.iter().any(|s| &src[s.range.clone()] == "[!TIP]"));
    }

}
