use eframe::egui::{Color32, FontId, TextFormat, text::LayoutJob};
use std::sync::LazyLock;
use syntect::{
    easy::HighlightLines,
    highlighting::{Color, HighlightState, StyleModifier, Theme, ThemeItem, ThemeSettings},
    parsing::{ParseState, SyntaxSet},
    util::LinesWithEndings,
};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x27, 0x28, 0x22);
const FOREGROUND: Color32 = Color32::from_rgb(0xf8, 0xf8, 0xf2);
static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static MONOKAI: LazyLock<Theme> = LazyLock::new(monokai);

fn color(rgb: u32) -> Color {
    Color {
        r: (rgb >> 16) as u8,
        g: (rgb >> 8) as u8,
        b: rgb as u8,
        a: 255,
    }
}

fn monokai() -> Theme {
    Theme {
        name: Some("Monokai".into()),
        settings: ThemeSettings {
            foreground: Some(color(0xf8f8f2)),
            background: Some(color(0x272822)),
            ..Default::default()
        },
        scopes: [
            ("comment", 0x75715e),
            ("string", 0xe6db74),
            (
                "constant.numeric, constant.language, constant.character",
                0xae81ff,
            ),
            ("keyword, storage", 0xf92672),
            ("storage.type, support.type, support.class", 0x66d9ef),
            ("entity.name.function, support.function", 0xa6e22e),
            ("variable.parameter", 0xfd971f),
        ]
        .into_iter()
        .map(|(scope, rgb)| ThemeItem {
            scope: scope.parse().expect("valid Monokai scope"),
            style: StyleModifier {
                foreground: Some(color(rgb)),
                ..Default::default()
            },
        })
        .collect(),
        ..Default::default()
    }
}

type State = (HighlightState, ParseState);

/// A line parsed from the state `before` it, which left the state `after`.
struct Line {
    text: String,
    before: State,
    after: State,
    spans: Vec<(usize, Color32)>,
}

/// Keep parsing out of the 60 Hz repaint path when neither text nor font changes, and an edit
/// from parsing more than the lines it changes: a long cell takes over 100 ms as a whole.
#[derive(Default)]
pub struct JavaScriptHighlight {
    cached: Option<(FontId, LayoutJob)>,
    lines: Vec<Line>,
}

impl JavaScriptHighlight {
    pub fn layout(&mut self, text: &str, font: FontId) -> LayoutJob {
        if let Some((cached_font, job)) = &self.cached
            && cached_font == &font
            && job.text == text
        {
            return job.clone();
        }
        self.parse(text);
        let mut job = LayoutJob::default();
        for line in &self.lines {
            let mut start = 0;
            for &(length, color) in &line.spans {
                let format = TextFormat::simple(font.clone(), color);
                job.append(&line.text[start..start + length], 0.0, format);
                start += length;
            }
        }
        self.cached = Some((font, job.clone()));
        job
    }

    /// Makes `lines` those of `text`, taking over each old line with the same text and the same
    /// state before it, found at its place from the start or from the end. Returns how many were
    /// parsed.
    fn parse(&mut self, text: &str) -> usize {
        let texts: Vec<&str> = LinesWithEndings::from(text).collect();
        let mut old: Vec<Option<Line>> = self.lines.drain(..).map(Some).collect();
        let mut state = start();
        let mut parsed = 0;
        for (index, text) in texts.iter().enumerate() {
            let from_end = (index + old.len()).checked_sub(texts.len());
            let kept = [Some(index), from_end].into_iter().flatten().find(|&at| {
                matches!(old.get(at), Some(Some(line)) if line.text == *text && line.before == state)
            });
            let line = match kept.and_then(|at| old[at].take()) {
                Some(line) => line,
                None => {
                    parsed += 1;
                    parse_line(text, state)
                }
            };
            state = line.after.clone();
            self.lines.push(line);
        }
        parsed
    }
}

fn start() -> State {
    let syntax = SYNTAXES
        .find_syntax_by_extension("js")
        .expect("bundled JavaScript syntax");
    HighlightLines::new(syntax, &MONOKAI).state()
}

fn parse_line(text: &str, before: State) -> Line {
    let mut highlighter = HighlightLines::from_state(&MONOKAI, before.0.clone(), before.1.clone());
    let spans = match highlighter.highlight_line(text, &SYNTAXES) {
        Ok(spans) => (spans.into_iter())
            .map(|(style, fragment)| {
                let fg = style.foreground;
                (fragment.len(), Color32::from_rgb(fg.r, fg.g, fg.b))
            })
            .collect(),
        Err(_) => vec![(text.len(), FOREGROUND)],
    };
    Line {
        text: text.to_owned(),
        before,
        after: highlighter.state(),
        spans,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_color(job: &LayoutJob, token: &str) -> Color32 {
        let index = job.text.find(token).unwrap();
        job.sections
            .iter()
            .find(|section| section.byte_range.contains(&index.into()))
            .unwrap()
            .format
            .color
    }

    #[test]
    fn javascript_uses_monokai_and_preserves_unicode_and_line_endings() {
        let text = "// 日本語\r\nif (true) play('音', 42);\n/* multi\nline */\n";
        let job = JavaScriptHighlight::default().layout(text, FontId::monospace(14.0));
        assert_eq!(job.text, text);
        for (token, rgb) in [
            ("//", 0x75715e),
            ("if", 0xf92672),
            ("true", 0xae81ff),
            ("音", 0xe6db74),
            ("42", 0xae81ff),
            ("line */", 0x75715e),
        ] {
            let expected = color(rgb);
            assert_eq!(
                token_color(&job, token),
                Color32::from_rgb(expected.r, expected.g, expected.b),
                "{token}"
            );
        }
        assert_eq!(job.sections.first().unwrap().byte_range.start.0, 0);
        assert_eq!(job.sections.last().unwrap().byte_range.end.0, text.len());
    }

    #[test]
    fn edits_and_font_changes_invalidate_cached_highlighting() {
        let mut highlighter = JavaScriptHighlight::default();
        let font = FontId::monospace(14.0);
        highlighter.layout("/* open\n42", font.clone());
        let edited = highlighter.layout("/* closed */\n42", font);
        assert_eq!(
            token_color(&edited, "42"),
            Color32::from_rgb(0xae, 0x81, 0xff)
        );
        let resized = highlighter.layout(&edited.text, FontId::monospace(20.0));
        assert!(
            resized
                .sections
                .iter()
                .all(|s| s.format.font_id.size == 20.0)
        );
        assert!(
            highlighter
                .layout("", FontId::monospace(14.0))
                .text
                .is_empty()
        );
    }

    #[test]
    fn an_edit_parses_only_its_lines_and_looks_like_the_whole_parsed_anew() {
        let font = FontId::monospace(14.0);
        let line = |n: usize| format!("const a = {{b:'c', d:[1, {n:02}]}}; // e\n");
        let text: String = (0..50).map(line).collect();
        let mut highlighter = JavaScriptHighlight::default();
        assert_eq!(highlighter.parse(&text), 50);
        let at = line(0).len() * 20;
        // A line changed, one added, one removed, and a comment opened over all below.
        for (from, to, parsed) in [
            (at, at + 5, 1),
            (at, at, 1),
            (at, at + line(0).len(), 0),
            (at, at, 30),
        ] {
            let insert = match parsed {
                0 => "",
                30 => "/* ",
                _ if from == to => "let added = 1;\n",
                _ => "let",
            };
            let edited = format!("{}{insert}{}", &text[..from], &text[to..]);
            highlighter.parse(&text);
            assert_eq!(highlighter.parse(&edited), parsed, "{insert:?}");
            let job = highlighter.layout(&edited, font.clone());
            let anew = JavaScriptHighlight::default().layout(&edited, font.clone());
            assert_eq!(job.text, edited);
            assert!(job == anew, "{insert:?}");
        }
    }
}
