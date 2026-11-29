//! Configuration loaded from `$XDG_CONFIG_HOME/didattica-ui/config.toml` (or the
//! platform equivalent).

use serde::{Deserialize, Serialize};
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TerminalMode {
    /// Open the shell in a new terminal window. A desktop app cannot suspend
    /// itself like a TUI, so this is the only useful behaviour for `gs`.
    #[default]
    Current,
    Window,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Terminal {
    pub mode: TerminalMode,
    /// Terminal emulator used by `gs` and for launching terminal editors.
    pub command: String,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            mode: TerminalMode::Current,
            command: String::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub editor: String,
    pub shell: String,
    pub explorer: String,
    pub typst: String,
    pub zathura: String,
    pub bun: String,
    pub cache_dir: String,
    pub refresh_after_editor: bool,
    pub highlight_selected_row: bool,
    /// Font size used for the dense list/calendar text.
    pub font_size: f32,
    pub terminal: Terminal,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            editor: "nvim".to_string(),
            shell: String::new(),
            explorer: "xdg-open".to_string(),
            typst: "typst".to_string(),
            zathura: "zathura".to_string(),
            bun: "bun".to_string(),
            cache_dir: ".didattica-ui".to_string(),
            refresh_after_editor: true,
            highlight_selected_row: true,
            font_size: 14.0,
            terminal: Terminal::default(),
        }
    }
}

#[derive(Debug)]
pub struct ConfigError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "config {}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for ConfigError {}

impl ConfigError {
    fn new(path: &Path, message: impl Into<String>) -> Self {
        Self {
            path: path.to_path_buf(),
            message: message.into(),
        }
    }
}

/// Return the default configuration file path.
pub fn default_path() -> Result<PathBuf, String> {
    let base = if let Some(value) = non_empty(env::var("XDG_CONFIG_HOME").ok()) {
        PathBuf::from(value)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(env::var("HOME").map_err(|error| format!("config directory: {error}"))?)
            .join("Library")
            .join("Application Support")
    } else if cfg!(target_os = "windows") {
        PathBuf::from(env::var("APPDATA").map_err(|error| format!("config directory: {error}"))?)
    } else {
        PathBuf::from(env::var("HOME").map_err(|error| format!("config directory: {error}"))?)
            .join(".config")
    };
    Ok(base.join("didattica-ui").join("config.toml"))
}

/// Load `path`, creating a commented default file when it does not exist.
///
/// For convenience, a pre-existing `didattica-tui/config.toml` is used as the
/// starting point when the new file has not been created yet.
pub fn load(path: &Path) -> Result<Config, ConfigError> {
    if !path.exists() {
        if let Some(legacy) = legacy_path(path)
            && legacy.exists()
        {
            let text = fs::read_to_string(&legacy)
                .map_err(|error| ConfigError::new(&legacy, error.to_string()))?;
            let mut config: Config = toml::from_str(&text)
                .map_err(|error| ConfigError::new(&legacy, error.to_string()))?;
            config.normalize();
            write_default(path, &config)
                .map_err(|error| ConfigError::new(path, error.to_string()))?;
            return Ok(config);
        }
        write_default(path, &Config::default())
            .map_err(|error| ConfigError::new(path, error.to_string()))?;
    }

    let text =
        fs::read_to_string(path).map_err(|error| ConfigError::new(path, error.to_string()))?;
    let mut config: Config =
        toml::from_str(&text).map_err(|error| ConfigError::new(path, error.to_string()))?;
    config.normalize();
    Ok(config)
}

impl Config {
    fn normalize(&mut self) {
        self.editor = trimmed_or_else(&self.editor, || {
            first_non_empty([
                env::var("VISUAL").ok(),
                env::var("EDITOR").ok(),
                Some("nvim".to_string()),
            ])
        });

        self.shell = trimmed_or_else(&self.shell, || {
            first_non_empty([env::var("SHELL").ok(), Some("/bin/sh".to_string())])
        });

        self.explorer = trimmed_or_else(&self.explorer, || "xdg-open".to_string());
        self.typst = trimmed_or_else(&self.typst, || "typst".to_string());
        self.zathura = trimmed_or_else(&self.zathura, || "zathura".to_string());
        self.bun = trimmed_or_else(&self.bun, || "bun".to_string());
        self.cache_dir = trimmed_or_else(&self.cache_dir, || ".didattica-ui".to_string());
        self.terminal.command = trimmed_or_else(&self.terminal.command, || {
            first_non_empty([env::var("TERMINAL").ok()])
        });
        if !(10.0..=28.0).contains(&self.font_size) {
            self.font_size = 14.0;
        }
    }
}

fn trimmed_or_else(value: &str, fallback: impl FnOnce() -> String) -> String {
    let value = value.trim();
    if value.is_empty() {
        fallback()
    } else {
        value.to_string()
    }
}

fn first_non_empty(values: impl IntoIterator<Item = Option<String>>) -> String {
    values
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_string())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn legacy_path(path: &Path) -> Option<PathBuf> {
    let directory = path.parent()?.parent()?;
    Some(directory.join("didattica-tui").join("config.toml"))
}

fn write_default(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)
            .map_err(|error| format!("create config directory: {error}"))?;
    }
    let text = format!(
        r#"# didattica-ui configuration
#
# Format: TOML. The file is created automatically on first run.
# It is compatible with didattica-tui/config.toml.

editor = "{}"                # $VISUAL/$EDITOR are used only when empty
shell = "{}"                 # empty -> $SHELL
explorer = "{}"              # external file manager for gx
typst = "{}"                 # executable; use a wrapper for extra args
zathura = "{}"
bun = "{}"                   # runs materiale/scripts/tui.ts
cache_dir = "{}"   # relative to the materiale root
refresh_after_editor = {}
highlight_selected_row = {}
font_size = {}             # 10..28

[terminal]
# "current" and "window" both open a new terminal window from the GUI.
mode = "{}"
command = "{}"               # e.g. "alacritty", "kitty", "foot"
"#,
        escape_toml(&config.editor),
        escape_toml(&config.shell),
        escape_toml(&config.explorer),
        escape_toml(&config.typst),
        escape_toml(&config.zathura),
        escape_toml(&config.bun),
        escape_toml(&config.cache_dir),
        config.refresh_after_editor,
        config.highlight_selected_row,
        config.font_size,
        match config.terminal.mode {
            TerminalMode::Current => "current",
            TerminalMode::Window => "window",
        },
        escape_toml(&config.terminal.command),
    );
    fs::write(path, text).map_err(|error| format!("write config {}: {error}", path.display()))
}

fn escape_toml(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Split a simple command line. This intentionally matches the TUI: no shell
/// quoting, just whitespace-separated words.
pub fn split_command(value: &str) -> Vec<String> {
    value.split_whitespace().map(ToString::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_empty_values() {
        let mut config = Config {
            editor: "  ".into(),
            shell: "".into(),
            cache_dir: "".into(),
            font_size: 99.0,
            ..Config::default()
        };
        config.normalize();
        assert!(!config.editor.is_empty());
        assert!(!config.shell.is_empty());
        assert_eq!(config.cache_dir, ".didattica-ui");
        assert_eq!(config.font_size, 14.0);
    }

    #[test]
    fn splits_simple_commands() {
        assert_eq!(
            split_command("alacritty --working-directory"),
            ["alacritty", "--working-directory"]
        );
    }
}
