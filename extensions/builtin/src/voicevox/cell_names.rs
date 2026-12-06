//! The `character: '...'` and `style: '...'` a script cell names its singer with.
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

/// The first `<key>: '<value>'` of each key, with a quoted value in `'`, `"` or `` ` ``.
static ARGUMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^\w$.])(character|style)\s*:\s*(?:'((?:\\.|[^'\\\n])*)'|"((?:\\.|[^"\\\n])*)"|`((?:\\.|[^`\\])*)`)"#,
    )
    .unwrap()
});

/// A quoted name: its text and its byte range in the cell, quotes excluded.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Name {
    pub text: String,
    bytes: Range<usize>,
    quote: char,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Names {
    pub character: Option<Name>,
    pub style: Option<Name>,
}

/// The names in `cell`.
pub(super) fn read(cell: &str) -> Names {
    let mut names = Names::default();
    for found in ARGUMENT.captures_iter(cell) {
        let slot = match &found[1] {
            "character" => &mut names.character,
            _ => &mut names.style,
        };
        let (value, quote) = [(2, '\''), (3, '"'), (4, '`')]
            .into_iter()
            .find_map(|(group, quote)| found.get(group).map(|value| (value, quote)))
            .unwrap();
        slot.get_or_insert(Name {
            text: value.as_str().to_owned(),
            bytes: value.range(),
            quote,
        });
    }
    names
}

/// `cell` with the names found replaced, and `caret` (a character offset) moved with the
/// text before it. `None` when the cell names neither.
pub(super) fn rewrite(
    cell: &str,
    caret: usize,
    names: &Names,
    character: &str,
    style: &str,
) -> Option<(String, usize)> {
    let mut edits: Vec<(&Name, &str)> = [(&names.character, character), (&names.style, style)]
        .into_iter()
        .filter_map(|(name, text)| name.as_ref().map(|name| (name, text)))
        .collect();
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(name, _)| std::cmp::Reverse(name.bytes.start));
    let caret_byte = byte(cell, caret);
    let mut cell = cell.to_owned();
    let mut caret = caret;
    for (name, text) in edits {
        let text = escape(text, name.quote);
        let old = cell[name.bytes.clone()].chars().count();
        let new = text.chars().count();
        if caret_byte >= name.bytes.end {
            caret = caret + new - old;
        } else if caret_byte > name.bytes.start {
            caret = cell[..name.bytes.start].chars().count() + new;
        }
        cell.replace_range(name.bytes.clone(), &text);
    }
    Some((cell, caret))
}

fn escape(text: &str, quote: char) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == quote {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn byte(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(at, _)| at)
}
