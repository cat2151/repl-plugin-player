//! Where the time of a patch selection goes: one `patch_select` line per selection in the
//! session log, so a long wait the user reports can be traced to its part.
//!
//! `__replPatchSelect` (script-api.js) brackets a selection with `patchTiming.begin` and
//! `patchTiming.end`; the waits inside this process's Rust are collected here in between.
//! The frame monitor tells the rest: its stall lines carry the same wall clock.
use serde_json::{Map, Value, json};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

thread_local! {
    /// Milliseconds by part, each without the parts measured inside it.
    static PARTS: RefCell<Vec<(&'static str, f64)>> = const { RefCell::new(Vec::new()) };
    /// What the parts measured inside the current one took.
    static INNER: Cell<f64> = const { Cell::new(0.0) };
    static LINES: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Runs `run` as a part of the selection.
pub fn part<T>(name: &'static str, run: impl FnOnce() -> T) -> T {
    let outer = INNER.replace(0.0);
    let start = Instant::now();
    let result = run();
    let took = ms(start.elapsed());
    let own = took - INNER.get();
    INNER.set(outer + took);
    PARTS.with_borrow_mut(|parts| match parts.iter_mut().find(|p| p.0 == name) {
        Some(part) => part.1 += own,
        None => parts.push((name, own)),
    });
    result
}

/// A line about something other than a selection that the user waits for.
pub fn line(line: Value) {
    LINES.with_borrow_mut(|lines| lines.push(line));
}

/// The lines since the last call.
pub fn take_lines() -> Vec<Value> {
    LINES.take()
}

pub fn dispatch(api: &str, input: &Value) -> Result<Value, String> {
    match api {
        "patchTiming.begin" => {
            PARTS.take();
            Ok(Value::Null)
        }
        "patchTiming.end" => {
            let mut selection = input["selection"].as_object().cloned().unwrap_or_default();
            finish(&mut selection);
            line(Value::Object(selection));
            Ok(Value::Null)
        }
        other => Err(crate::i18n::render("f027", &[("other", other.to_string())])),
    }
}

/// Adds the parts measured here to those of the script.
fn finish(selection: &mut Map<String, Value>) {
    let total = selection.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
    let mut parts = match selection.remove("parts") {
        Some(Value::Object(parts)) => parts,
        _ => Map::new(),
    };
    for (name, took) in PARTS.take() {
        parts.insert(name.into(), json!(took));
    }
    // Below the clock of the script.
    parts.retain(|_, took| took.as_f64().is_some_and(|took| took >= 1.0));
    let known: f64 = parts.values().filter_map(Value::as_f64).sum();
    parts.insert("other".into(), json!((total - known).max(0.0)));
    for took in parts.values_mut() {
        *took = json!(took.as_f64().unwrap_or(0.0).round());
    }
    selection.insert("parts".into(), Value::Object(parts));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(milliseconds: u64) {
        std::thread::sleep(Duration::from_millis(milliseconds));
    }

    #[test]
    fn a_selection_is_one_line_whose_parts_add_up_to_its_time() {
        dispatch("patchTiming.begin", &Value::Null).unwrap();
        // A loaded machine oversleeps, so the bounds are measured, not fixed.
        let start = Instant::now();
        part("state", || {
            wait(20);
            part("roots", || wait(40));
        });
        part("state", || wait(20));
        let whole = ms(start.elapsed());
        let selection = json!({"selection":{"operation":"use", "startMs":10_000, "ms":60_000,
            "parts":{"load":60, "create":0}}});
        dispatch("patchTiming.end", &selection).unwrap();

        let [line] = take_lines().try_into().unwrap();
        assert_eq!(
            (&line["startMs"], &line["ms"]),
            (&json!(10_000), &json!(60_000))
        );
        let parts = line["parts"].as_object().unwrap();
        let took = |name: &str| parts[name].as_f64().unwrap();
        assert!(took("state") >= 40.0, "{line}");
        assert!(took("roots") >= 40.0, "{line}");
        // Each part is rounded.
        assert!(took("state") + took("roots") <= whole + 1.0, "{line}");
        assert_eq!(took("load"), 60.0);
        assert!(!parts.contains_key("create"), "{line}");
        let sum: f64 = parts.values().filter_map(Value::as_f64).sum();
        assert!((sum - 60_000.0).abs() < 3.0, "{line}");
    }

    #[test]
    fn what_came_before_a_selection_is_not_its_part() {
        part("catalog", || wait(5));
        dispatch("patchTiming.begin", &Value::Null).unwrap();
        dispatch("patchTiming.end", &json!({"selection":{"ms":3}})).unwrap();
        assert_eq!(take_lines()[0]["parts"], json!({"other":3.0}));
        assert!(take_lines().is_empty());
    }
}
