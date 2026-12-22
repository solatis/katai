//! The tests of the files below `stages/`, the templates of the stage texts.
//! A template may hold values, loops and comments, and no condition
//! (ADR-10). The tests read the files as text and hold each tag against the
//! forms that are allowed, because a list of what is refused would miss a
//! form, such as a `match` or a filter.
//! The tests do not see the type of a value, so they miss one hidden
//! condition. Where a template has a field `note: Option<&str>`, the loop
//! `{% for n in note %}` prints its line only where there is a note, as an
//! `if` would. The review of a change has to find such a loop.

use std::fs;
use std::path::{Path, PathBuf};

use proptest::prelude::*;

/// Says whether `word` names a value or a field of one, as `pull.number`.
fn is_value(word: &str) -> bool {
    word.split('.').all(|name| {
        name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

/// Says whether a tag that opens with `open` and holds `inner` is allowed: a
/// comment, a value, `for <entry> in <list>` or `endfor`.
fn is_allowed(open: &str, inner: &str) -> bool {
    // These marks trim the space beside a tag, as in `{%- endfor %}`, and say
    // nothing of its form.
    let marks = ['-', '+', '~'];
    let words: Vec<&str> = inner
        .trim_start_matches(marks)
        .trim_end_matches(marks)
        .split_whitespace()
        .collect();
    match (open, words.as_slice()) {
        ("{#", _) | ("{%", ["endfor"]) => true,
        ("{{", [value]) => is_value(value),
        ("{%", ["for", entry, "in", list]) => is_value(entry) && is_value(list),
        _ => false,
    }
}

/// Returns where the first tag of `text` opens, or `None` where it has none.
fn next_opening_mark(text: &str) -> Option<usize> {
    ["{{", "{%", "{#"]
        .iter()
        .filter_map(|open| text.find(open))
        .min()
}

/// Finds the end of a tag. `open` is the tag's opening mark and `after` is
/// the text behind it. Returns the position of the closing mark in `after`,
/// or `None` where the tag has no end.
fn closing_mark(open: &str, after: &str) -> Option<usize> {
    after.find(match open {
        "{{" => "}}",
        "{%" => "%}",
        // A comment ends at its first `#}` here, although askama lets a
        // comment hold another one. A tag behind the inner comment is then
        // held against the allowed forms too, so the check refuses more than
        // it has to.
        _ => "#}",
    })
}

/// Returns the first tag of `text` that a template may not hold, or `None`
/// where every tag is allowed. A tag without its end is refused, and is
/// returned with the rest of the text.
fn first_refused_tag(text: &str) -> Option<&str> {
    // The function reads the text from tag to tag and stops at the first one
    // that is not allowed.
    //
    // 1. We find the next opening mark, of a value, a block or a comment.
    // 2. We find the closing mark that belongs to it. The mark of another
    //    kind of tag does not end it, so a comment may hold a whole block.
    // 3. We hold what stands between the two against the allowed forms, and
    //    go on behind the tag.
    let mut rest = text;

    // 1. find the next opening mark
    while let Some(at) = next_opening_mark(rest) {
        // An opening mark is two bytes long, and so is a closing mark.
        let (open, after) = rest[at..].split_at(2);

        // 2. find its closing mark
        let Some(end) = closing_mark(open, after) else {
            return Some(&rest[at..]);
        };

        // 3. check the tag
        if !is_allowed(open, &after[..end]) {
            // `end` counts from behind the opening mark, so the length of
            // the tag is `end` and the two marks.
            return Some(&rest[at..at + 2 + end + 2]);
        }
        rest = &after[end + 2..];
    }
    None
}

/// Returns the path of each file below `folder`, whatever its extension,
/// because the `path` of a template's type in Rust may name a file with any
/// extension. It leaves out the `AGENTS.md` files
/// and `.gitattributes`, which are no texts.
fn templates_below(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .expect("the folder of the templates is readable")
        .map(|entry| entry.expect("an entry of the folder is readable").path())
        .flat_map(|path| {
            if path.is_dir() {
                templates_below(&path)
            } else {
                vec![path]
            }
        })
        .filter(|path| !path.ends_with("AGENTS.md") && !path.ends_with(".gitattributes"))
        .collect()
}

#[test]
fn a_template_holds_only_values_loops_and_comments() {
    let templates = templates_below(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stages"));
    // Without a template, the loop below would pass and check nothing.
    assert_ne!(templates, Vec::<PathBuf>::new());
    for path in templates {
        let text = fs::read_to_string(&path).expect("a template is readable text");
        assert_eq!(first_refused_tag(&text), None, "{}", path.display());
    }
}

/// Draws a piece of a template that is allowed: plain text, a value, a
/// comment or a loop.
fn piece() -> impl Strategy<Value = String> {
    let value = || "[a-z_][a-z0-9_]{0,5}(\\.[a-z_][a-z0-9_]{0,5}){0,2}";
    prop_oneof![
        "[a-z .\n]{0,12}",
        value().prop_map(|v| format!("{{{{ {v} }}}}")),
        // A tag inside a comment is part of the comment.
        proptest::sample::select(vec!["{# a note #}", "{# {% if x %} #}"]).prop_map(str::to_owned),
        value().prop_map(|v| format!("{{% for i in {v} %}}\n- {{{{ i }}}}\n{{%- endfor %}}")),
    ]
}

proptest! {
    #[test]
    fn only_values_loops_and_comments_are_allowed(
        before in proptest::collection::vec(piece(), 0..5),
        after in proptest::collection::vec(piece(), 0..5),
    ) {
        let (before, after) = (before.concat(), after.concat());
        let allowed = format!("{before}{after}");
        prop_assert_eq!(first_refused_tag(&allowed), None);

        let refused = [
            ("an if", "{% if x %}"),
            ("a trimmed if", "{%- if x -%}"),
            ("a match", "{% match x %}"),
            ("a loop with a condition", "{% for p in ps if p.open %}"),
            ("an else", "{% else %}"),
            ("a filter", "{{ x|default(1) }}"),
            ("a call", "{{ x.unwrap_or(1) }}"),
        ];
        for (name, tag) in refused {
            let text = format!("{before}{tag}{after}");
            prop_assert_eq!(first_refused_tag(&text), Some(tag), "{}", name);
        }

        // A tag without its end takes the rest of the text, so it stands
        // last.
        let unfinished = [
            ("a value without its end", "{{ x"),
            ("a loop without its end", "{% for i in xs"),
            ("a comment without its end", "{# a note"),
        ];
        for (name, tag) in unfinished {
            let text = format!("{before}{tag}");
            prop_assert_eq!(first_refused_tag(&text), Some(tag), "{}", name);
        }
    }
}
