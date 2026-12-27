use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

include!(concat!(env!("OUT_DIR"), "/builtin_snippets.rs"));
const STARTUP_SOURCE: &str = "builtin/try-play.js";
/// The first cell with the easy style on; only it is run once the host is ready.
const EASY_SOURCE: &str = "builtin/easy-init.js";
/// The cell after it, an example of one call per cell, followed by an empty cell.
const EASY_EXAMPLE: &str = "builtin/easy-play.js";

// Follow the trial workflow; unlisted built-ins and user snippets use name order.
const BUILTIN_ORDER: &[&str] = &[
    "easy-init",
    "easy-play",
    "easy-play-zundamon",
    "easy-play-tracks",
    "easy-play-loop",
    "easy-reset",
    "easy-change-patch",
    "easy-change-effect",
    "try-play",
    "try-init-saw",
    "try-chords",
    "try-preset",
    "try-delay",
    "try-surge-ui",
    "try-effect-ui",
    "try-mml",
    "try-loop-mml",
    "try-loop-mml-multi-track",
    "try-evolving-sequencer",
    "try-end-evolve",
    "try-instrument",
    "try-parameter-ui",
    "try-patch-browse",
    "try-cut-paste",
    "try-change-patch",
    "try-change-effect",
    "try-performance-pads",
    "try-scale-snap",
    "try-dual-scope",
    "try-dual-note-flow",
    "try-dual-spectrum",
    "try-dual-lissajous",
    "try-dual-spectrogram",
    "try-arpeggiator",
    "try-arpeggiator-realtime",
    "try-layout-preset",
    "try-layout-history",
    "try-auto-layout",
    "try-track-scales",
    "try-track-overview",
    "try-signal-graph",
    "try-spectrum-overlay",
    "try-spectrum-delta",
    "try-lissajous-overlay",
    "try-gain-delta",
    "try-event-list",
    "try-step-sequencer",
    "try-mascot",
    "try-sing-zundamon",
    "try-change-voicevox",
    "try-pattern-song",
    "try-amen-break",
    "try-console8",
    "play",
    "play-loop",
    "stop-playback",
    "show-timeline",
    "show-execution",
    "show-javascript",
    "show-console",
    "show-scope",
    "show-log",
    "show-reference",
    "show-keyboard",
    "show-instrument-ui",
    "show-effect-ui",
    "add-scope",
    "add-note-flow",
    "add-spectrum",
    "add-lissajous",
    "add-spectrogram",
    "close-panes",
    "list-scope-targets",
    "set-scope-target",
    "show-scope-target",
    "set-track-volume",
    "set-solo-mute",
    "close-parameter-ui",
    "add-midi-clip",
    "start-recording",
    "stop-recording",
    "show-recording-monitor",
    "audio-to-midi",
    "save-project",
    "load-project",
    "show-project-requirements",
    "uapmd-samples",
    "freeze-track",
    "unfreeze-track",
    "show-track-freeze",
    "set-buffer-multiplier",
    "set-min-processor-state",
    "reload-patch-catalog",
    "set-multiple-instances",
    "reload",
];

#[derive(Clone, Debug)]
pub struct Snippet {
    pub name: String,
    pub group: &'static str,
    /// Extra words the filter searches, from the snippet's `// @search ` lines.
    pub keywords: String,
    pub code: String,
}

impl Snippet {
    /// Moves the `// @search ` lines out of the code, which then inserts without them.
    fn from_file(name: String, group: &'static str, code: &str) -> Self {
        let mut keywords = Vec::new();
        let code = code
            .split_inclusive('\n')
            .filter(|line| {
                let words = line.trim().strip_prefix("// @search ");
                keywords.extend(words);
                words.is_none()
            })
            .collect();
        Self {
            name,
            group,
            keywords: keywords.join(" "),
            code,
        }
    }
}

pub struct Library {
    pub builtin: PathBuf,
    pub user: Option<PathBuf>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            builtin: builtin_directory(
                &crate::resources::executable_directory()
                    .expect("Executable directory validated at startup"),
            ),
            user: std::env::var_os("LOCALAPPDATA")
                .map(|root| PathBuf::from(root).join("repl-plugin-player/snippets")),
        }
    }
}

impl Library {
    /// Resolve explicit namespaces using the same roots as the snippet browser.
    /// A present external catalog is authoritative, including missing-file errors.
    pub fn source(&self, name: &str) -> Result<String, String> {
        let resolve = || -> Result<String, String> {
            let (group, relative) = name
                .split_once('/')
                .ok_or("Expected builtin/... or user/...")?;
            if !relative.ends_with(".js") || relative.contains('\\') {
                return Err("Expected a relative .js path with forward slashes".into());
            }
            for part in relative.split('/') {
                valid_name(part)?;
            }
            let (root, builtin) = match group {
                "builtin" => (&self.builtin, true),
                "user" => (
                    self.user
                        .as_ref()
                        .ok_or("User snippet directory unavailable")?,
                    false,
                ),
                _ => return Err("Expected builtin/... or user/...".into()),
            };
            if builtin && !root.try_exists().map_err(|e| e.to_string())? {
                return EMBEDDED
                    .iter()
                    .find(|(path, _)| *path == relative)
                    .map(|(_, code)| localize_builtin(code))
                    .ok_or_else(|| "Embedded script not found".into());
            }
            let root = root.canonicalize().map_err(|e| e.to_string())?;
            let path = root
                .join(relative)
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if !path.starts_with(&root) {
                return Err("Script resolves outside its snippet directory".into());
            }
            let code = read(&path)?;
            Ok(if builtin {
                localize_builtin(&code)
            } else {
                code
            })
        };
        resolve().map_err(|error| format!("{name}: {error}"))
    }

    pub fn initial(&self, easy: bool) -> Result<String, String> {
        if !easy {
            return self.source(STARTUP_SOURCE);
        }
        Ok(format!(
            "{}\n// %%\n{}\n// %%\n",
            self.source(EASY_SOURCE)?.trim_end(),
            self.source(EASY_EXAMPLE)?.trim_end()
        ))
    }

    pub fn load(&self) -> Result<Vec<Snippet>, String> {
        let mut result = if self
            .builtin
            .try_exists()
            .map_err(|error| error.to_string())?
        {
            directory(&self.builtin, "Built-in")?
        } else {
            EMBEDDED
                .iter()
                .filter(|(path, _)| !path.contains('/'))
                .map(|(name, code)| {
                    Snippet::from_file(
                        Path::new(name)
                            .file_stem()
                            .and_then(|name| name.to_str())
                            .expect("Embedded JS path")
                            .into(),
                        "Built-in",
                        &localize_builtin(code),
                    )
                })
                .collect()
        };
        if let Some(user) = &self.user
            && user.try_exists().map_err(|error| error.to_string())?
        {
            result.extend(directory(user, "User")?);
        }
        result.sort_by_key(|snippet| {
            let rank = if snippet.group == "Built-in" {
                BUILTIN_ORDER.iter().position(|name| *name == snippet.name)
            } else {
                None
            };
            // easy-* then try-* lead even when missing from the order.
            (
                snippet.group,
                lead(&snippet.name),
                rank.unwrap_or(usize::MAX),
                snippet.name.to_lowercase(),
            )
        });
        Ok(result)
    }

    pub fn save(&self, name: &str, code: &str) -> Result<PathBuf, String> {
        let name = valid_name(name)?;
        if code.trim().is_empty() {
            return Err(crate::i18n::t("m071").into());
        }
        let directory = self.user.as_ref().ok_or(crate::i18n::t("m072"))?;
        fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let path = directory.join(format!("{name}.js"));
        // Never replace an existing snippet. The user can edit its .js file.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if let Err(error) = file
            .write_all(code.as_bytes())
            .and_then(|_| file.sync_all())
        {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(format!("{}: {error}", path.display()));
        }
        Ok(path)
    }
}

// easy-* (the easy layer, which their order builds up) before try-* before the rest.
fn lead(name: &str) -> u8 {
    if name.starts_with("easy-") {
        0
    } else if name.starts_with("try-") {
        1
    } else {
        2
    }
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn directory(path: &Path, group: &'static str) -> Result<Vec<Snippet>, String> {
    let mut result = Vec::new();
    for entry in fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_file()
            || !entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
        {
            continue;
        }
        let file = entry.path();
        let name = file
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or(crate::i18n::t("m073"))?;
        let code = read(&file)?;
        result.push(Snippet::from_file(
            name.into(),
            group,
            &if group == "Built-in" {
                localize_builtin(&code)
            } else {
                code
            },
        ));
    }
    Ok(result)
}

fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if name.is_empty()
        || name.chars().count() > 100
        || name.ends_with('.')
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        || reserved.contains(&base.as_str())
    {
        return Err(crate::i18n::t("m074").into());
    }
    Ok(name)
}

#[cfg(test)]
#[path = "snippets_tests.rs"]
mod tests;

pub(crate) fn localize_builtin(code: &str) -> String {
    code.split_inclusive('\n')
        .map(|line| {
            let content = line.trim_start_matches([' ', '\t']);
            let indent = &line[..line.len() - content.len()];
            for prefix in ["// @text ", "// %% @text "] {
                if let Some(key) = content.trim_end_matches(['\r', '\n']).strip_prefix(prefix) {
                    return format!(
                        "{indent}{}{}{}",
                        if prefix.contains("%%") {
                            "// %% "
                        } else {
                            "// "
                        },
                        crate::i18n::t(key),
                        if line.ends_with('\n') { "\n" } else { "" }
                    );
                }
            }
            line.to_owned()
        })
        .collect()
}

fn builtin_directory(directory: &Path) -> PathBuf {
    crate::resources::project_root(directory)
        .unwrap_or_else(|| directory.to_owned())
        .join("snippets/builtin")
}
