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

/// A quoted name: its text and its byte range in the code, quotes excluded.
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

/// The names in the cell that holds `caret` (a character offset).
pub(super) fn read(code: &str, caret: usize) -> Names {
    let cell = crate::execution::request(code, caret, caret, crate::execution::Scope::Cell).chars;
    let start = byte(code, cell.start);
    let end = byte(code, cell.end);
    let mut names = Names::default();
    for found in ARGUMENT.captures_iter(&code[start..end]) {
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
            bytes: start + value.start()..start + value.end(),
            quote,
        });
    }
    names
}

/// `code` with the names found replaced, and `caret` moved with the text before it.
/// `None` when the cell names neither.
pub(super) fn rewrite(
    code: &str,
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
    let caret_byte = byte(code, caret);
    let mut code = code.to_owned();
    let mut caret = caret;
    for (name, text) in edits {
        let text = escape(text, name.quote);
        let old = code[name.bytes.clone()].chars().count();
        let new = text.chars().count();
        if caret_byte >= name.bytes.end {
            caret = caret + new - old;
        } else if caret_byte > name.bytes.start {
            caret = code[..name.bytes.start].chars().count() + new;
        }
        code.replace_range(name.bytes.clone(), &text);
    }
    Some((code, caret))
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

fn byte(code: &str, chars: usize) -> usize {
    code.char_indices()
        .nth(chars)
        .map_or(code.len(), |(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "// %%\nplay('a', {character: '四国めたん', style: \"ノーマル\"});\n// %%\nplay('b', { style:'あまあま', character : `ずんだもん` });\n// %%\nplay('c');\n";

    fn caret_in(cell: &str) -> usize {
        CODE[..CODE.find(cell).unwrap()].chars().count()
    }

    #[test]
    fn the_caret_cell_names_are_read() {
        let first = read(CODE, caret_in("play('a'"));
        assert_eq!(first.character.unwrap().text, "四国めたん");
        assert_eq!(first.style.unwrap().text, "ノーマル");
        let second = read(CODE, caret_in("play('b'"));
        assert_eq!(second.character.unwrap().text, "ずんだもん");
        assert_eq!(second.style.unwrap().text, "あまあま");
        assert_eq!(read(CODE, caret_in("play('c'")), Names::default());
    }

    #[test]
    fn only_the_caret_cell_is_rewritten_and_the_caret_follows_its_text() {
        let caret = caret_in("play('b'") + "play('b', { style:'あまあま', ".chars().count();
        let names = read(CODE, caret);
        let (code, moved) = rewrite(CODE, caret, &names, "春日部つむぎ", "ヘロヘロ声").unwrap();
        assert_eq!(
            code,
            CODE.replace(
                "style:'あまあま', character : `ずんだもん`",
                "style:'ヘロヘロ声', character : `春日部つむぎ`"
            )
        );
        let after: String = code.chars().skip(moved).take(9).collect();
        assert_eq!(after, "character");
    }

    #[test]
    fn a_cell_naming_nothing_is_kept_and_quotes_are_escaped() {
        assert_eq!(
            rewrite(CODE, caret_in("play('c'"), &Names::default(), "x", "y"),
            None
        );
        let code = "play({character: 'a'})";
        let (code, _) = rewrite(code, 0, &read(code, 0), "it's", "y").unwrap();
        assert_eq!(code, r"play({character: 'it\'s'})");
    }

    #[test]
    fn keys_inside_longer_names_are_not_names() {
        let names = read("play({querystyle: 'x', fontcharacter: 'y'})", 0);
        assert_eq!(names, Names::default());
    }
}
