//! Keeping an open document and its file in step when another program, such
//! as a coding agent, writes the file while it is open.
//!
//! Three texts take part: the base, which is the file as CrowMD last read or
//! wrote it; ours, the editor's text; and theirs, the file as it is now.

use std::ops::Range;

/// One change from an old text to a new one: these lines of the old text
/// give way to `text`.
#[derive(Debug, PartialEq, Eq)]
pub struct Edit {
    pub lines: Range<usize>,
    pub text: String,
}

/// The changes, in order, that turn `old` into `new`, line by line. Lines
/// keep their `\n`, so the last one may have none.
pub fn line_edits(old: &str, new: &str) -> Vec<Edit> {
    if old == new {
        return Vec::new();
    }
    let mut opts = diffy::DiffOptions::new();
    opts.set_context_len(0);
    let patch = opts.create_patch(old, new);
    patch
        .hunks()
        .iter()
        .map(|h| {
            // Unified diff numbering: from 1, or the line before when empty.
            let r = h.old_range();
            let start = if r.is_empty() { r.start() } else { r.start() - 1 };
            let text = h
                .lines()
                .iter()
                .filter_map(|l| match l {
                    diffy::Line::Insert(s) => Some(*s),
                    _ => None,
                })
                .collect();
            Edit { lines: start..start + r.len(), text }
        })
        .collect()
}

/// What to do about the file on disk.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing changed on disk since we last saw it.
    Same,
    /// The editor should hold `text`. `clean` when that is what the file
    /// holds too, so nothing is left to save.
    Apply { text: String, clean: bool },
    /// The file and the editor changed the same lines.
    Conflict,
}

pub fn reconcile(base: &str, ours: &str, theirs: &str) -> Outcome {
    if theirs == base {
        return Outcome::Same;
    }
    if ours == theirs || ours == base {
        return Outcome::Apply { text: theirs.to_string(), clean: true };
    }
    match diffy::merge(base, ours, theirs) {
        Ok(text) => {
            let clean = text == theirs;
            Outcome::Apply { text, clean }
        }
        Err(_) => Outcome::Conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(old: &str, edits: &[Edit]) -> String {
        let mut lines: Vec<String> = old.split_inclusive('\n').map(str::to_string).collect();
        for e in edits.iter().rev() {
            lines.splice(e.lines.clone(), std::iter::once(e.text.clone()));
        }
        lines.concat()
    }

    #[test]
    fn edits_rebuild_the_new_text() {
        let cases = [
            ("a\nb\nc\n", "a\nB\nc\n"),
            ("a\nb\nc\n", "a\nc\n"),
            ("a\nb\nc\n", "x\na\nb\nc\nd\n"),
            ("a\nb\nc", "a\nb\nc\n"),
            ("a\nb\nc\n", "a\nb\nc"),
            ("", "hello\n"),
            ("hello\n", ""),
            ("1\n2\n3\n4\n5\n6\n7\n", "1\nTWO\n3\n4\n5\nSIX\n7\nEIGHT\n"),
        ];
        for (old, new) in cases {
            assert_eq!(apply(old, &line_edits(old, new)), new, "{old:?} -> {new:?}");
        }
    }

    #[test]
    fn edits_touch_only_what_changed() {
        let e = line_edits("1\n2\n3\n4\n5\n", "1\n2\nthree\n4\n5\n");
        assert_eq!(e, vec![Edit { lines: 2..3, text: "three\n".into() }]);
    }

    #[test]
    fn unchanged_file_is_left_alone() {
        assert_eq!(reconcile("a\n", "a\nmine\n", "a\n"), Outcome::Same);
    }

    #[test]
    fn clean_editor_takes_the_file() {
        assert_eq!(
            reconcile("a\n", "a\n", "a\ntheirs\n"),
            Outcome::Apply { text: "a\ntheirs\n".into(), clean: true }
        );
    }

    #[test]
    fn edits_in_different_places_merge() {
        let base = "one\ntwo\nthree\nfour\nfive\n";
        let ours = "ONE\ntwo\nthree\nfour\nfive\n";
        let theirs = "one\ntwo\nthree\nfour\nFIVE\n";
        assert_eq!(
            reconcile(base, ours, theirs),
            Outcome::Apply { text: "ONE\ntwo\nthree\nfour\nFIVE\n".into(), clean: false }
        );
    }

    #[test]
    fn edits_to_the_same_line_conflict() {
        assert_eq!(reconcile("a\nb\nc\n", "a\nmine\nc\n", "a\ntheirs\nc\n"), Outcome::Conflict);
    }
}
