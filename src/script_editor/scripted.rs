//! `repl.editor.replace`: a script runs while the GUI lends the engine out, so it changes a
//! copy of the editor's text, and the editor makes the same change at its next frame. The code
//! run last is searched first: of two copies of a cell, the one that runs is changed.
use super::ScriptEditor;
use crate::i18n::{render, t};
use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
};
use serde_json::Value;
use std::{cell::RefCell, ops::Range};

#[derive(Default)]
struct Shared {
    /// The editor's text with `edits` made; `None` without the GUI.
    code: Option<String>,
    edits: Vec<(String, String)>,
    /// The bytes of `code` run last; empty before the first run.
    ran: Range<usize>,
}

thread_local! { static SHARED: RefCell<Shared> = RefCell::default(); }

/// The bytes of `old` in `code`, where it has to be exactly once.
fn only(code: &str, old: &str) -> Result<Range<usize>, String> {
    let key = match (code.find(old), code.rfind(old)) {
        _ if old.is_empty() => "editor_replace_missing",
        (Some(first), Some(last)) if first == last => return Ok(first..first + old.len()),
        (None, _) => "editor_replace_missing",
        _ => "editor_replace_ambiguous",
    };
    Err(render(key, &[("old", old.to_owned())]))
}

/// The first of `olds` that is exactly once in the bytes `ran` of `code`, or else in all of it,
/// and where. With none, the error is that of the first.
fn find<'a>(
    code: &str,
    ran: &Range<usize>,
    olds: &[&'a str],
) -> Result<(&'a str, Range<usize>), String> {
    let mut failed = String::new();
    for within in [ran.clone(), 0..code.len()] {
        for (index, old) in olds.iter().enumerate() {
            match only(&code[within.clone()], old) {
                Ok(at) => return Ok((old, within.start + at.start..within.start + at.end)),
                Err(error) if index == 0 => failed = error,
                Err(_) => {}
            }
        }
    }
    Err(failed)
}

/// The bytes `range` of `from` in `to`, which a change to one stretch of it made. A bound
/// inside the stretch moves out to its edge.
fn carry(range: &Range<usize>, from: &str, to: &str) -> Range<usize> {
    let same = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum()
    };
    let before = same(&mut from.chars().zip(to.chars()));
    let after = same(&mut (from[before..].chars().rev()).zip(to[before..].chars().rev()));
    let tail = from.len() - after;
    let start = match range.start {
        at if at >= tail => to.len() - (from.len() - at),
        at => at.min(before),
    };
    let end = match range.end {
        at if at <= before => at,
        at => to.len() - (from.len() - at.max(tail)),
    };
    start..end.max(start)
}

/// Puts `new` in the place of the first of `olds` that `find` finds.
pub fn replace(olds: &[&str], new: &str) -> Result<Value, String> {
    SHARED.with_borrow_mut(|shared| {
        let code = shared.code.as_mut().ok_or(t("ui_gui_only"))?;
        let (old, at) = find(code, &shared.ran, olds)?;
        let before = code.clone();
        code.replace_range(at, new);
        shared.ran = carry(&shared.ran, &before, code);
        shared.edits.push((old.to_owned(), new.to_owned()));
        Ok(Value::Null)
    })
}

/// Call with the editor's `code` right before `request` runs.
pub fn will_run(code: &str, request: &crate::execution::Request) {
    let byte = |at| code.char_indices().nth(at).map_or(code.len(), |(i, _)| i);
    let ran = byte(request.chars.start)..byte(request.chars.end);
    SHARED.with_borrow_mut(|shared| {
        // Typed since the start of this pass, when the scripts' changes are made in it.
        if shared.edits.is_empty() && shared.code.as_deref() != Some(code) {
            shared.code = Some(code.to_owned());
        }
        shared.ran = (shared.code.as_deref()).map_or(0..0, |shared| carry(&ran, code, shared));
    });
}

impl ScriptEditor {
    /// Makes the scripts' replacements in `code`, each one undo step, and gives scripts the
    /// text. Call at the start of each pass. The error is the last replacement that typing
    /// since made impossible.
    pub fn take_scripted(&mut self, ctx: &egui::Context, code: &mut String) -> Result<(), String> {
        let Shared {
            code: seen,
            edits,
            mut ran,
        } = SHARED.take();
        let seen = match seen {
            Some(seen) if seen == *code => seen,
            seen => {
                ran = carry(&ran, &seen.unwrap_or_default(), code);
                code.clone()
            }
        };
        let mut result = Ok(());
        for (old, new) in &edits {
            match find(code, &ran, &[old]) {
                Ok(_) if old == new => {}
                Ok((_, at)) => {
                    let before = code.clone();
                    self.replace_unfocused(ctx, code, at, new);
                    ran = carry(&ran, &before, code);
                }
                Err(error) => result = Err(error),
            }
        }
        SHARED.set(Shared {
            code: Some(if edits.is_empty() { seen } else { code.clone() }),
            edits: Vec::new(),
            ran,
        });
        result
    }

    /// Replaces the bytes `at` as one undo step, leaving the focus, the scroll and the folds,
    /// and the caret on the text it is on.
    fn replace_unfocused(
        &mut self,
        ctx: &egui::Context,
        code: &mut String,
        at: Range<usize>,
        new: &str,
    ) {
        let start = code[..at.start].chars().count();
        let end = start + code[at.clone()].chars().count();
        let length = new.chars().count();
        let moved = |index: usize| match index {
            index if index >= end => index - end + start + length,
            index => index.min(start + length),
        };
        let range = |primary, secondary| CCursorRange {
            primary: CCursor::new(primary),
            secondary: CCursor::new(secondary),
            h_pos: None,
        };
        let id = egui::Id::unique("script_text");
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let mut undoer = state.undoer();
        // Only the text before: the undoer compares the caret too, so with the new text added
        // a click into the editor would make the first undo a move of the caret.
        undoer.add_undo(&(range(self.primary, self.secondary), code.clone()));
        state.set_undoer(undoer);
        code.replace_range(at, new);
        if let Some(cursor) = state.cursor.char_range() {
            let (primary, secondary) = (cursor.primary.index.0, cursor.secondary.index.0);
            (state.cursor).set_char_range(Some(range(moved(primary), moved(secondary))));
        }
        state.store(ctx, id);
        self.primary = moved(self.primary);
        self.secondary = moved(self.secondary);
        self.caret = self.caret.map(moved);
        self.flash = None;
    }
}

#[cfg(test)]
mod tests;
