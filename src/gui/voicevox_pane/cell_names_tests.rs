//! The singer names of the caret's cell, as the app cuts the cell and the builtin DLL reads
//! and rewrites it.
use super::splice;
use crate::execution::{Request, Scope, request};
use repl_extension_api::voicevox::Edit;

const CODE: &str = "// %%\nplay('a', {character: '四国めたん', style: \"ノーマル\"});\n// %%\nplay('b', { style:'あまあま', character : `ずんだもん` });\n// %%\nplay('c');\n";

type Names = (Option<String>, Option<String>);

/// The builtin DLL's `symbol`.
///
/// # Safety
/// `T` must be the signature the DLL exports `symbol` with.
unsafe fn builtin<T: Copy>(symbol: &[u8]) -> T {
    unsafe { crate::extension::probe("builtin", symbol).unwrap() }
}

fn caret_in(code: &str, cell: &str) -> usize {
    code[..code.find(cell).unwrap()].chars().count()
}

fn cell(code: &str, caret: usize) -> Request {
    request(code, caret, caret, Scope::Cell)
}

/// The names of the cell that holds `caret`.
fn read(code: &str, caret: usize) -> Names {
    // SAFETY: The signature of the DLL's export.
    let names = unsafe { builtin::<fn(&str) -> Names>(b"repl_voicevox_names") };
    names(&cell(code, caret).code)
}

/// `code` with the caret's cell naming `character` and `style`, and the caret moved.
fn rewrite(code: &str, caret: usize, character: &str, style: &str) -> Option<(String, usize)> {
    // SAFETY: The signature of the DLL's export.
    let rewrite = unsafe {
        builtin::<fn(&str, usize, &str, &str) -> Option<(String, usize)>>(b"repl_voicevox_rewrite")
    };
    let cell = cell(code, caret);
    let inside = caret.saturating_sub(cell.chars.start);
    let (text, moved) = rewrite(&cell.code, inside, character, style)?;
    Some(splice(
        code,
        &cell,
        caret,
        Edit {
            cell: text,
            caret: moved,
        },
    ))
}

fn named(character: &str, style: &str) -> Names {
    (Some(character.to_owned()), Some(style.to_owned()))
}

#[test]
fn the_caret_cell_names_are_read() {
    assert_eq!(
        read(CODE, caret_in(CODE, "play('a'")),
        named("四国めたん", "ノーマル")
    );
    assert_eq!(
        read(CODE, caret_in(CODE, "play('b'")),
        named("ずんだもん", "あまあま")
    );
    assert_eq!(read(CODE, caret_in(CODE, "play('c'")), (None, None));
}

#[test]
fn only_the_caret_cell_is_rewritten_and_the_caret_follows_its_text() {
    let caret = caret_in(CODE, "play('b'") + "play('b', { style:'あまあま', ".chars().count();
    let (code, moved) = rewrite(CODE, caret, "春日部つむぎ", "ヘロヘロ声").unwrap();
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
    assert_eq!(rewrite(CODE, caret_in(CODE, "play('c'"), "x", "y"), None);
    let code = "play({character: 'a'})";
    let (code, _) = rewrite(code, 0, "it's", "y").unwrap();
    assert_eq!(code, r"play({character: 'it\'s'})");
}

#[test]
fn keys_inside_longer_names_are_not_names() {
    let names = read("play({querystyle: 'x', fontcharacter: 'y'})", 0);
    assert_eq!(names, (None, None));
}
