//! Find matches the text as it reads, not only as it is typed in the file: a
//! phrase is found across Markdown marks (`**`, `|`, `[`…), across line
//! breaks, and without minding case or accents.
//!
//! The query becomes a regex, run over the whole text, hidden marks
//! included. GtkSourceView's own search can't be used: it skips the text
//! Write mode hides, and then puts its matches in the wrong place. Nor can
//! GLib's regex: it checks the whole text again for each match, which takes
//! seconds on a long note with many matches.

/// Marks that can sit between the words of what reads as one phrase. One
/// that is in the query itself is taken literally instead.
const MARKS: &str = "*_~`|>#\\[]";

/// Letters and the accented forms that count as the same letter.
const ACCENTS: &[(char, &str)] = &[
    ('a', "àáâãäåāăą"),
    ('c', "çćĉċč"),
    ('d', "ďđ"),
    ('e', "èéêëēĕėęě"),
    ('g', "ĝğġģ"),
    ('h', "ĥħ"),
    ('i', "ìíîïĩīĭįı"),
    ('j', "ĵ"),
    ('k', "ķ"),
    ('l', "ĺļľŀł"),
    ('n', "ñńņňŉ"),
    ('o', "òóôõöøōŏő"),
    ('r', "ŕŗř"),
    ('s', "śŝşšș"),
    ('t', "ţťŧț"),
    ('u', "ùúûüũūŭůűų"),
    ('w', "ŵ"),
    ('y', "ýÿŷ"),
    ('z', "źżž"),
];

/// The letter without its accent, in lower case.
fn plain(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    ACCENTS.iter().find(|(_, forms)| forms.contains(c)).map_or(c, |(base, _)| *base)
}

/// `chars` as a regex character class, or `None` when there are none.
fn class(chars: impl IntoIterator<Item = char>) -> Option<String> {
    let mut s = String::from("[");
    for c in chars {
        if matches!(c, '\\' | ']' | '[' | '^' | '-') {
            s.push('\\');
        }
        s.push(c);
    }
    (s.len() > 1).then(|| s + "]")
}

/// The regex for `query`, for a case-insensitive search. `None` for an
/// empty query.
pub fn pattern(query: &str) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let marks = class(MARKS.chars().filter(|m| !query.contains(*m)));
    // Between two letters of a word: marks, if any.
    let gap = marks.as_ref().map(|m| format!("{m}*")).unwrap_or_default();
    // A space: any run of spaces, line breaks and marks with a space in it.
    let space = match &marks {
        Some(m) => format!("(?:{m}|\\s)*\\s(?:{m}|\\s)*"),
        None => "\\s+".to_string(),
    };
    let mut out = String::new();
    let mut after_char = false;
    let mut chars = query.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            out.push_str(&space);
            after_char = false;
            continue;
        }
        if after_char {
            out.push_str(&gap);
        }
        let base = plain(c);
        match ACCENTS.iter().find(|(b, _)| *b == base) {
            Some((b, forms)) => out.push_str(&class(std::iter::once(*b).chain(forms.chars())).unwrap_or_default()),
            None => out.push_str(&regex::escape(&c.to_string())),
        }
        after_char = true;
    }
    Some(out)
}

/// Where `query` is found in `text`, as character offsets.
pub fn find_all(text: &str, query: &str) -> Vec<(i32, i32)> {
    let Some(p) = pattern(query) else { return Vec::new() };
    let Ok(re) = regex::RegexBuilder::new(&p).case_insensitive(true).build() else { return Vec::new() };
    // Byte offsets to character offsets, in one pass: they only grow.
    let (mut byte, mut chars) = (0, 0);
    let mut at = |to: usize| {
        chars += text[byte..to].chars().count();
        byte = to;
        chars as i32
    };
    re.find_iter(text)
        .map(|m| {
            let a = at(m.start());
            (a, at(m.end()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(query: &str, text: &str) -> Option<String> {
        let re = regex::RegexBuilder::new(&pattern(query).unwrap()).case_insensitive(true).build().unwrap();
        re.find(text).map(|m| m.as_str().to_string())
    }

    #[test]
    fn across_marks() {
        assert_eq!(finds("con negrita", "Texto con **negrita** y").as_deref(), Some("con **negrita"));
        assert_eq!(finds("enlace bonito", "un [enlace bonito](x)").as_deref(), Some("enlace bonito"));
        assert_eq!(finds("Precio 10", "| Precio | 10 € |").as_deref(), Some("Precio | 10"));
    }

    #[test]
    fn across_line_breaks() {
        assert_eq!(finds("partida que continúa", "partida que\ncontinúa en").as_deref(), Some("partida que\ncontinúa"));
        assert_eq!(finds("quote goes on", "> a quote\n> goes on").as_deref(), Some("quote\n> goes on"));
    }

    #[test]
    fn without_case_or_accents() {
        assert_eq!(finds("cancion", "# Canción de").as_deref(), Some("Canción"));
        assert_eq!(finds("CANCIÓN", "una cancion").as_deref(), Some("cancion"));
        assert_eq!(finds("linea", "Una línea").as_deref(), Some("línea"));
        assert_eq!(finds("ano", "el año").as_deref(), Some("año"));
    }

    #[test]
    fn marks_in_the_query_are_literal() {
        assert_eq!(finds("C#", "C and C# and C++").as_deref(), Some("C#"));
        assert_eq!(finds("**", "a **b**").as_deref(), Some("**"));
        assert_eq!(finds("snake_case", "snakecase snake_case").as_deref(), Some("snake_case"));
    }

    #[test]
    fn regex_characters_are_plain() {
        assert_eq!(finds("1.5 (beta)?", "v1x5 or 1.5 (beta)?").as_deref(), Some("1.5 (beta)?"));
    }

    #[test]
    fn words_still_need_their_space() {
        assert_eq!(finds("con negrita", "connegrita"), None);
    }

    #[test]
    fn finds_all_as_characters() {
        // "ñ" and "é" are two bytes each: offsets must count characters.
        assert_eq!(find_all("año, AÑO y **ano**", "año"), vec![(0, 3), (5, 8), (13, 16)]);
        assert_eq!(find_all("café\ncafé", "cafe"), vec![(0, 4), (5, 9)]);
        assert!(find_all("nada", "algo").is_empty());
        assert!(find_all("nada", "").is_empty());
    }
}
