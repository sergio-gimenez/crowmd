//! Syntax highlighting for fenced code blocks, shared by the editor (as text
//! tags) and the preview (as HTML spans). Tokens carry a semantic `Role`, not
//! a color, so switching the color scheme never needs a re-parse.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex};

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

use crate::palette::Role;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

pub type Tokens = Arc<Vec<(usize, usize, Role)>>;

static CACHE: LazyLock<Mutex<HashMap<u64, Tokens>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Scope prefixes, tried innermost scope first. Order matters: more specific
/// prefixes come before their parents.
static RULES: LazyLock<Vec<(Scope, Role)>> = LazyLock::new(|| {
    let r = |s: &str, role| (Scope::new(s).expect("scope"), role);
    vec![
        r("comment", Role::Comment),
        r("string.regexp", Role::Regex),
        r("constant.character.escape", Role::Escape),
        r("string", Role::String),
        r("constant.numeric", Role::Number),
        r("constant.character", Role::String),
        r("constant.language", Role::Constant),
        r("constant", Role::Constant),
        r("support.constant", Role::Constant),
        r("keyword.operator.word", Role::Keyword),
        r("keyword.operator", Role::Operator),
        r("keyword", Role::Keyword),
        r("storage", Role::Keyword),
        r("variable.language", Role::Keyword),
        r("entity.name.function", Role::Function),
        r("support.function", Role::Function),
        r("variable.function", Role::Function),
        r("meta.function-call.identifier", Role::Function),
        r("support.type.property-name", Role::Property),
        r("entity.name.tag", Role::Tag),
        r("entity.other.attribute-name", Role::Attribute),
        r("entity.name.type", Role::Type),
        r("entity.name.class", Role::Type),
        r("entity.name.struct", Role::Type),
        r("entity.name.enum", Role::Type),
        r("entity.name.trait", Role::Type),
        r("entity.name.interface", Role::Type),
        r("entity.name.namespace", Role::Type),
        r("entity.other.inherited-class", Role::Type),
        r("support.type", Role::Type),
        r("support.class", Role::Type),
        r("entity.name.label", Role::Property),
        r("variable.other.member", Role::Property),
        r("variable.other.property", Role::Property),
        r("meta.property-name", Role::Property),
        r("variable.parameter", Role::Property),
        r("meta.annotation", Role::Attribute),
        r("meta.decorator", Role::Attribute),
        r("entity.name", Role::Type),
        r("markup.inserted", Role::Inserted),
        r("markup.deleted", Role::Deleted),
        r("markup.changed", Role::Number),
        r("meta.diff.range", Role::Function),
        r("markup.heading", Role::Keyword),
        r("markup.bold", Role::Constant),
        r("markup.italic", Role::Attribute),
        r("markup.raw", Role::String),
        r("markup.underline.link", Role::Function),
        r("invalid", Role::Deleted),
        r("punctuation", Role::Punct),
    ]
});

fn alias(lang: &str) -> &str {
    match lang {
        "shell" | "sh" | "zsh" | "console" | "shellsession" | "bash" => "bash",
        "js" | "javascript" | "mjs" | "cjs" => "js",
        "ts" | "typescript" => "ts",
        "tsx" => "tsx",
        "golang" => "go",
        "c++" | "cxx" => "cpp",
        "objective-c" | "objc" => "m",
        "py" | "python3" => "py",
        "rs" => "rust",
        "yml" => "yaml",
        "docker" => "dockerfile",
        "jsonc" | "json5" => "json",
        "proto" => "protobuf",
        "hcl" => "terraform",
        "patch" => "diff",
        "kt" => "kotlin",
        "ps1" | "pwsh" => "powershell",
        "tex" | "latex" => "tex",
        "md" => "markdown",
        other => other,
    }
}

pub fn find_syntax(lang: &str) -> Option<&'static SyntaxReference> {
    let lang = lang.trim().to_ascii_lowercase();
    if lang.is_empty() || matches!(lang.as_str(), "text" | "plain" | "plaintext" | "txt") {
        return None;
    }
    let ss: &'static SyntaxSet = &SYNTAXES;
    let a = alias(&lang);
    ss.find_syntax_by_token(a)
        .or_else(|| ss.find_syntax_by_token(&lang))
        .or_else(|| ss.find_syntax_by_name(&lang))
        .or_else(|| {
            ss.syntaxes()
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(&lang))
        })
}

/// Load the syntax definitions off the critical path.
pub fn warm_up() {
    std::thread::spawn(|| {
        LazyLock::force(&SYNTAXES);
        LazyLock::force(&RULES);
    });
}

fn role_of(stack: &[Scope]) -> Option<Role> {
    let rules = &*RULES;
    let mut found: Option<Role> = None;
    for scope in stack.iter().rev() {
        if let Some((_, role)) = rules.iter().find(|(p, _)| p.is_prefix_of(*scope)) {
            found = Some(*role);
            break;
        }
    }
    // Quote characters of strings and comment markers take the color of
    // what they delimit.
    if found == Some(Role::Punct) {
        for scope in stack.iter().rev() {
            for (p, role) in rules.iter() {
                if matches!(role, Role::String | Role::Comment | Role::Regex)
                    && p.is_prefix_of(*scope)
                {
                    return Some(*role);
                }
            }
        }
    }
    found
}

/// Byte ranges (relative to `code`) and their roles. `None` when the
/// language is unknown.
pub fn tokens(lang: &str, code: &str) -> Option<Tokens> {
    let syntax = find_syntax(lang)?;
    let key = {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        syntax.name.hash(&mut h);
        code.hash(&mut h);
        h.finish()
    };
    if let Some(t) = CACHE.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Some(t);
    }

    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut out: Vec<(usize, usize, Role)> = Vec::new();
    let mut push = |s: usize, e: usize, r: Option<Role>| {
        if s >= e {
            return;
        }
        if let Some(r) = r {
            if let Some(last) = out.last_mut() {
                if last.1 == s && last.2 == r {
                    last.1 = e;
                    return;
                }
            }
            out.push((s, e, r));
        }
    };
    let mut base = 0usize;
    for line in LinesWithEndings::from(code) {
        let ops = state.parse_line(line, &SYNTAXES).ok()?;
        let mut last = 0usize;
        for (i, op) in ops {
            if i > last {
                push(base + last, base + i, role_of(stack.as_slice()));
                last = i;
            }
            stack.apply(&op).ok()?;
        }
        let content_end = line.trim_end_matches(['\n', '\r']).len();
        if content_end > last {
            push(base + last, base + content_end, role_of(stack.as_slice()));
        }
        base += line.len();
    }
    let t = Arc::new(out);
    if let Ok(mut c) = CACHE.lock() {
        if c.len() > 512 {
            c.clear();
        }
        c.insert(key, t.clone());
    }
    Some(t)
}

pub fn escape_html(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

/// Highlighted HTML (no wrapping `<pre>`/`<code>`).
pub fn html(lang: &str, code: &str) -> String {
    let mut out = String::with_capacity(code.len() * 2);
    match tokens(lang, code) {
        Some(toks) => {
            let mut pos = 0;
            for &(s, e, role) in toks.iter() {
                if s > pos {
                    escape_html(&code[pos..s], &mut out);
                }
                out.push_str("<span class=\"tk-");
                out.push_str(role.class());
                out.push_str("\">");
                escape_html(&code[s..e], &mut out);
                out.push_str("</span>");
                pos = e;
            }
            if pos < code.len() {
                escape_html(&code[pos..], &mut out);
            }
        }
        None => escape_html(code, &mut out),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_keywords_and_strings() {
        let code = "fn main() {\n    let s = \"hi\"; // note\n}\n";
        let toks = tokens("rust", code).expect("rust syntax");
        let has = |text: &str, role: Role| {
            toks.iter().any(|&(s, e, r)| &code[s..e] == text && r == role)
        };
        assert!(has("fn", Role::Keyword), "{toks:?}");
        assert!(has("main", Role::Function), "{toks:?}");
        assert!(toks.iter().any(|&(s, e, r)| code[s..e].contains("hi") && r == Role::String));
        assert!(toks.iter().any(|&(s, e, r)| code[s..e].contains("note") && r == Role::Comment));
    }

    #[test]
    fn aliases_resolve() {
        for l in ["ts", "typescript", "sh", "shell", "toml", "yaml", "dockerfile", "py", "go", "json", "c++", "sql", "nix", "zig", "kotlin", "swift"] {
            assert!(find_syntax(l).is_some(), "no syntax for {l}");
        }
        assert!(find_syntax("text").is_none());
    }
}
