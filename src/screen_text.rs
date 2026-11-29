//! Text bound for the screen, with the user's own directories taken out of every path:
//! a path under the app's user directory shows from there (`projects\untitled.uapmdz`),
//! and any other path under the user profile starts with `~`. Separators may be `\`,
//! `/` or JSON's `\\`, in any mix, and case does not matter.
use regex::Regex;
use std::{borrow::Cow, path::Path, sync::LazyLock};

struct Rule {
    pattern: Regex,
    replacement: &'static str,
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let user = crate::resources::user_directory().ok();
    let profile = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from);
    rules(user.as_deref(), profile.as_deref())
});

fn rules(user: Option<&Path>, profile: Option<&Path>) -> Vec<Rule> {
    let mut rules = Vec::new();
    if let Some(pattern) = user.and_then(|path| path_pattern(path, "[\\\\/]+")) {
        rules.push(Rule {
            pattern,
            replacement: "",
        });
    }
    if let Some(pattern) = profile.and_then(|path| path_pattern(path, "")) {
        rules.push(Rule {
            pattern,
            replacement: "~",
        });
    }
    rules
}

/// `path` with any run of separators between its components, then `tail`; a path
/// ending in a word character ends at a word boundary, so `C:\Users\user` misses `C:\Users\user2`.
fn path_pattern(path: &Path, tail: &str) -> Option<Regex> {
    let parts: Vec<String> = path
        .to_str()?
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .map(regex::escape)
        .collect();
    let last = parts.last()?;
    let boundary = if tail.is_empty() && last.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
        "\\b"
    } else {
        ""
    };
    Regex::new(&format!("(?i){}{boundary}{tail}", parts.join("[\\\\/]+"))).ok()
}

fn apply<'a>(rules: &[Rule], text: &'a str) -> Cow<'a, str> {
    let mut out = Cow::Borrowed(text);
    for rule in rules {
        if let Cow::Owned(replaced) = rule.pattern.replace_all(&out, rule.replacement) {
            out = Cow::Owned(replaced);
        }
    }
    out
}

pub fn mask(text: &str) -> Cow<'_, str> {
    apply(&RULES, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &str = r"C:\Users\user";

    fn mask(text: &str) -> String {
        let rules = rules(
            Some(Path::new(r"C:\Users\user\AppData\Local\repl-plugin-player")),
            Some(Path::new(PROFILE)),
        );
        apply(&rules, text).into_owned()
    }

    #[test]
    fn a_path_under_the_user_directory_shows_from_there() {
        assert_eq!(
            mask(r"C:\Users\user\AppData\Local\repl-plugin-player\projects/untitled.uapmdz"),
            "projects/untitled.uapmdz"
        );
        assert_eq!(
            mask(r#""c:\\users\\USER\\AppData\\Local\\repl-plugin-player\\logs\\a.jsonl""#),
            r#""logs\\a.jsonl""#
        );
    }

    #[test]
    fn other_paths_under_the_profile_start_with_tilde() {
        assert_eq!(
            mask(r"x C:/Users/user/Desktop/a.js: not found, C:\Users\user"),
            r"x ~/Desktop/a.js: not found, ~"
        );
        assert_eq!(
            mask(r"C:\Users\user\AppData\Local\repl-plugin-player"),
            r"~\AppData\Local\repl-plugin-player"
        );
    }

    #[test]
    fn this_machines_project_path_shows_from_the_user_directory() {
        let user = crate::resources::user_directory().unwrap();
        let project = format!("{}/untitled.uapmdz", user.join("projects").display());
        assert_eq!(super::mask(&project), "projects/untitled.uapmdz");
        let profile = std::env::var("USERPROFILE").unwrap();
        assert_eq!(super::mask(&format!("{profile}\\a.js")), "~\\a.js");
    }

    #[test]
    fn a_longer_user_name_and_other_paths_are_kept() {
        let longer = format!(r"{PROFILE}2\a.js");
        for text in [longer.as_str(), r"D:\Users\user\a.js", "plain text"] {
            assert_eq!(mask(text), text);
        }
    }
}
