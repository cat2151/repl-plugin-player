use super::super::tests::{cursor, frame};
use super::*;
use egui::{Event, Key, Modifiers};

const CODE: &str = "// %% 猫\nlet mml = 'old';\nafter();\n";

fn undo() -> Vec<Event> {
    vec![Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL | Modifiers::COMMAND,
    }]
}

/// The editor drawn with `CODE` and the caret at `primary`..`secondary`.
fn editor(primary: usize, secondary: usize) -> (egui::Context, ScriptEditor, String) {
    let ctx = egui::Context::default();
    let mut editor = ScriptEditor::default();
    let mut code = CODE.to_owned();
    editor.take_scripted(&ctx, &mut code).unwrap();
    frame(&ctx, &mut editor, &mut code, vec![], true);
    cursor(&ctx, primary, secondary);
    frame(&ctx, &mut editor, &mut code, vec![], true);
    (ctx, editor, code)
}

fn chars_before(text: &str, needle: &str) -> usize {
    text[..text.find(needle).unwrap()].chars().count()
}

#[test]
fn a_replacement_keeps_the_focus_and_the_caret_and_is_one_undo_step() {
    let after = chars_before(CODE, "after");
    let (ctx, mut editor, mut code) = editor(after, after + 5);
    let id = egui::Id::unique("script_text");
    ctx.memory_mut(|memory| memory.surrender_focus(id));
    frame(&ctx, &mut editor, &mut code, vec![], true);

    assert_eq!(replace(&["'old'"], "\"new 'cf'\""), Ok(Value::Null));
    // A script sees its own change at once; the editor has it from its next frame.
    assert_eq!(replace(&["new"], "newer"), Ok(Value::Null));
    assert_eq!(code, CODE);
    editor.take_scripted(&ctx, &mut code).unwrap();
    frame(&ctx, &mut editor, &mut code, vec![], true);
    let new = CODE.replace("'old'", "\"newer 'cf'\"");
    assert_eq!(code, new);
    assert!(!ctx.memory(|memory| memory.has_focus(id)));
    let moved = chars_before(&new, "after");
    assert_eq!((editor.primary, editor.secondary), (moved + 5, moved));

    // A click elsewhere in the editor, then one undo per replacement.
    cursor(&ctx, 3, 3);
    frame(&ctx, &mut editor, &mut code, undo(), true);
    assert_eq!(code, CODE.replace("'old'", "\"new 'cf'\""));
    frame(&ctx, &mut editor, &mut code, undo(), true);
    assert_eq!(code, CODE);
    // Scripts find the text the undo brought back.
    editor.take_scripted(&ctx, &mut code).unwrap();
    assert_eq!(replace(&["'old'"], "'again'"), Ok(Value::Null));
}

#[test]
fn a_focused_editor_keeps_its_focus_and_a_caret_before_or_in_the_text_replaced() {
    for (caret, expected) in [(2, 2), (chars_before(CODE, "ld'"), 22)] {
        let (ctx, mut editor, mut code) = editor(caret, caret);
        replace(&["'old'"], "''").unwrap();
        editor.take_scripted(&ctx, &mut code).unwrap();
        let after = chars_before(&code, ";");
        frame(&ctx, &mut editor, &mut code, vec![], true);
        assert_eq!(code, CODE.replace("'old'", "''"));
        assert_eq!(editor.primary, expected.min(after));
        let id = egui::Id::unique("script_text");
        assert!(ctx.memory(|memory| memory.has_focus(id)));
        frame(&ctx, &mut editor, &mut code, undo(), true);
        assert_eq!(code, CODE);
    }
}

#[test]
fn text_absent_or_in_two_places_is_an_error_and_nothing_changes() {
    let (ctx, mut editor, mut code) = editor(0, 0);
    for old in ["none", "", "e", "\n"] {
        assert!(replace(&[old], "x").is_err(), "{old:?}");
    }
    // Two places that overlap are two places.
    assert!(only("aaa", "aa").is_err());
    editor.take_scripted(&ctx, &mut code).unwrap();
    assert_eq!(code, CODE);
    let undoer = |ctx| {
        let id = egui::Id::unique("script_text");
        egui::TextEdit::load_state(ctx, id).unwrap().undoer()
    };
    assert!(!undoer(&ctx).has_undo(&(editor_range(&editor), code.clone())));

    // Typed over before the editor's next frame.
    replace(&["'old'"], "'new'").unwrap();
    code = code.replace("old", "typed");
    let typed = code.clone();
    assert!(editor.take_scripted(&ctx, &mut code).is_err());
    assert_eq!(code, typed);
    assert!(replace(&["'typed'"], "'new'").is_ok());
}

fn editor_range(editor: &ScriptEditor) -> CCursorRange {
    CCursorRange::two(CCursor::new(editor.primary), CCursor::new(editor.secondary))
}

#[test]
fn without_the_gui_it_is_an_error() {
    assert_eq!(replace(&["a"], "b"), Err(t("ui_gui_only").into()));
}

/// Two copies of a cell, the second run, after an empty line typed at the top.
fn second_ran() -> (egui::Context, ScriptEditor, String) {
    let (ctx, mut editor, _) = editor(0, 0);
    let mut code = CODE.repeat(2);
    let cell = chars_before(CODE, "let");
    let start = CODE.chars().count() + cell;
    let request = crate::execution::request(&code, start, start, crate::execution::Scope::Cell);
    will_run(&code, &request);
    editor.take_scripted(&ctx, &mut code).unwrap();
    code.insert(0, '\n');
    editor.take_scripted(&ctx, &mut code).unwrap();
    (ctx, editor, code)
}

#[test]
fn the_cell_run_last_comes_before_its_copy() {
    let (ctx, mut editor, mut code) = second_ran();
    for (olds, new) in [
        (&["'old'"][..], "'newer, longer'"),
        (&["'newer, longer'", "'old'"], "'猫'"),
        (&["'猫'", "'newer, longer'", "'old'"], "'b'"),
    ] {
        replace(olds, new).unwrap();
        editor.take_scripted(&ctx, &mut code).unwrap();
        assert_eq!(code, format!("\n{CODE}{}", CODE.replace("'old'", new)));
    }

    // The cell put back by an undo, while its copy holds the text written last.
    code = format!("\n{}{CODE}", CODE.replace("'old'", "'b'"));
    editor.take_scripted(&ctx, &mut code).unwrap();
    replace(&["'b'", "'old'"], "'c'").unwrap();
    editor.take_scripted(&ctx, &mut code).unwrap();
    let (first, second) = (CODE.replace("'old'", "'b'"), CODE.replace("'old'", "'c'"));
    assert_eq!(code, format!("\n{first}{second}"));
}

#[test]
fn without_it_in_the_cell_run_last_the_whole_editor_is_searched() {
    let (ctx, mut editor, _) = second_ran();
    let mut code = format!("\n{CODE}");
    editor.take_scripted(&ctx, &mut code).unwrap();
    replace(&["'old'"], "'new'").unwrap();
    editor.take_scripted(&ctx, &mut code).unwrap();
    assert_eq!(code, format!("\n{}", CODE.replace("'old'", "'new'")));

    // Neither of two copies was run.
    code = format!("{}// %%\nrun();\n", CODE.repeat(2));
    let end = code.chars().count();
    let request = crate::execution::request(&code, end, end, crate::execution::Scope::Cell);
    will_run(&code, &request);
    assert!(replace(&["'old'"], "'new'").is_err());
}

#[test]
fn a_range_follows_what_is_typed_around_and_in_it() {
    for (from, to, expected) in [
        ("ab[cd]ef", "ab[cd]ef", "cd"),
        ("ab[cd]ef", "猫ab[cd]ef", "cd"),
        ("ab[cd]ef", "ab[cd]ef猫", "cd"),
        ("ab[cd]ef", "ab[c猫d]ef", "c猫d"),
        ("a猫[犬]e", "a猫x[犬]e", "犬"),
        ("ab[cd]ef", "abef", ""),
        ("ab[cd]ef", "", ""),
    ] {
        let start = from.find('[').unwrap();
        let end = from.find(']').unwrap() - 1;
        let plain = |text: &str| text.replace(['[', ']'], "");
        let to = plain(to);
        assert_eq!(&to[carry(&(start..end), &plain(from), &to)], expected);
    }
}
