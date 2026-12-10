//! Snapshot model produced by `materiale/scripts/tui.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::path::Path;
use std::process::Command;

fn default_true() -> bool {
    true
}

fn default_grade_range_min() -> f64 {
    3.0
}

fn default_grade_range_max() -> f64 {
    10.0
}

/// The snapshot consumed by both the TUI and this UI.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub version: i64,
    pub root: String,
    pub generated_at: String,
    pub tests: Vec<Test>,
    pub cohorts: Vec<Cohort>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Test {
    pub name: String,
    pub dir: String,
    pub descriptor_path: String,
    pub descriptor_relative: String,
    pub valid: bool,
    pub issues: Vec<String>,
    pub sets: Vec<Set>,
    pub attempts: Vec<Attempt>,
    pub students_count: i64,
    pub class_count: i64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Set {
    pub name: String,
    pub max_points: f64,
    pub laude_threshold: f64,
    pub exercise_count: i64,
    pub title: Option<String>,
    pub class: Option<String>,
    pub duration: Option<f64>,
    pub source: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub class: String,
    pub cohort: String,
    pub cohort_dir: String,
    pub slug: String,
    pub display_name: String,
    pub has_correction: bool,
    pub answer_dir: Option<String>,
    pub set: Option<String>,
    pub total: Option<f64>,
    pub max_points: Option<f64>,
    pub grade: Option<f64>,
    pub grade_converted: Option<f64>,
    pub grade_adjusted: Option<String>,
    #[serde(default)]
    pub grade_override: bool,
    pub grade_override_reason: Option<String>,
    pub grade_max: Option<f64>,
    pub lode: Option<bool>,
    #[serde(default = "default_true")]
    pub count_in_stats: bool,
    pub valid: bool,
    pub via: String,
    pub test_override: bool,
    pub correction_path: String,
    pub correction_source: String,
    pub overrides: Vec<Override>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cohort {
    pub class: String,
    pub name: String,
    pub dir: String,
    pub manifest_path: String,
    pub manifest_relative: String,
    pub valid: bool,
    pub issues: Vec<String>,
    pub manifest: Option<Manifest>,
    pub test_name: Option<String>,
    pub test_path: Option<String>,
    pub test_valid: bool,
    pub test_issues: Vec<String>,
    pub answer_dir: String,
    pub answer_count: i64,
    pub correction_count: i64,
    pub class_size: i64,
    pub stats_source: String,
    pub students: Vec<Student>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub test: Option<String>,
    pub date: Option<String>,
    pub publish: bool,
    pub force_publish: bool,
    pub name: Option<String>,
    pub answer_folder: String,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub import_answers: bool,
    #[serde(default = "default_true")]
    pub count_in_stats: bool,
    #[serde(default = "default_grade_range_min")]
    pub grade_range_min: f64,
    #[serde(default = "default_grade_range_max")]
    pub grade_range_max: f64,
    pub grade_hard_min: Option<f64>,
    pub grade_hard_max: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Student {
    pub slug: String,
    pub display_name: String,
    pub class: String,
    pub cohort: String,
    pub cohort_dir: String,
    pub has_correction: bool,
    pub has_answers: bool,
    pub correction_path: Option<String>,
    pub answer_dir: Option<String>,
    pub valid: bool,
    pub issues: Vec<String>,
    pub effective_test: Option<String>,
    pub test_override: bool,
    pub set: Option<String>,
    pub total: Option<f64>,
    pub max_points: Option<f64>,
    pub grade: Option<f64>,
    pub grade_converted: Option<f64>,
    pub grade_adjusted: Option<String>,
    #[serde(default)]
    pub grade_override: bool,
    pub grade_override_reason: Option<String>,
    pub grade_max: Option<f64>,
    pub lode: Option<bool>,
    #[serde(default = "default_true")]
    pub count_in_stats: bool,
    pub overrides: Vec<Override>,
    pub correction_source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Override {
    pub field: String,
    pub manifest_value: Value,
    pub correction_value: Value,
}

/// The materiale root is missing one of its expected files.
#[derive(Debug)]
pub struct RootError {
    pub root: String,
    pub missing: String,
}

impl fmt::Display for RootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} non trovato in {}: esegui didattica-ui dalla root di materiale o passa --root",
            self.missing, self.root
        )
    }
}

impl std::error::Error for RootError {}

/// Check that `root` looks like the materiale repository.
pub fn validate_root(root: &Path) -> Result<(), RootError> {
    for relative in [
        Path::new("content").join("students.json"),
        Path::new("scripts").join("tui.ts"),
        Path::new("typst-components").join("src").join("lib.typ"),
    ] {
        if !root.join(&relative).exists() {
            return Err(RootError {
                root: root.display().to_string(),
                missing: relative.display().to_string(),
            });
        }
    }
    Ok(())
}

/// Load a snapshot by running `bun scripts/tui.ts state` inside `root`.
pub fn load(root: &Path, bun: &str, typst: &str) -> Result<State, String> {
    let output = Command::new(bun)
        .arg(Path::new("scripts").join("tui.ts"))
        .arg("state")
        .current_dir(root)
        .env("DIDATTICA_TYPST", typst)
        .output()
        .map_err(|error| format!("snapshot materiale: {error}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let message = if !stderr.trim().is_empty() {
            stderr.trim()
        } else if !stdout.trim().is_empty() {
            stdout.trim()
        } else {
            "comando terminato con errore"
        };
        return Err(format!("snapshot materiale: {message}"));
    }

    from_json(&output.stdout)
}

/// Decode and validate a snapshot. Keeping this separate makes the loader
/// testable without a materiale checkout.
pub fn from_json(bytes: &[u8]) -> Result<State, String> {
    let state: State = serde_json::from_slice(bytes)
        .map_err(|error| format!("snapshot materiale: JSON non valido: {error}"))?;
    if state.version != 1 {
        return Err(format!(
            "snapshot materiale: versione non supportata: {}",
            state.version
        ));
    }
    Ok(state)
}

/// Format an optional number the way the TUI does: trim trailing zeros.
pub fn format_points(value: Option<f64>) -> String {
    let Some(value) = value else {
        return "—".to_string();
    };
    let mut text = format!("{value:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

pub fn format_grade(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_string(), |value| format!("{value:.1}"))
}

pub fn pointer_string(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

pub fn value_string(value: &Value) -> String {
    match value {
        Value::Null => "∅".to_string(),
        Value::String(text) if text.is_empty() => "∅".to_string(),
        Value::String(text) => text.clone(),
        Value::Bool(value) => value.to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_snapshot_fixture() {
        let state = from_json(include_bytes!("../tests/fixtures/state.json")).unwrap();
        assert_eq!(state.version, 1);
        assert_eq!(state.tests.len(), 1);
        assert_eq!(state.cohorts.len(), 1);
        assert_eq!(state.cohorts[0].students.len(), 2);
        assert_eq!(state.tests[0].attempts[0].display_name, "Mario Rossi");
    }

    #[test]
    fn rejects_unsupported_versions() {
        let json = include_str!("../tests/fixtures/state.json").replacen(
            "\"version\": 1",
            "\"version\": 2",
            1,
        );
        let error = from_json(json.as_bytes()).unwrap_err();
        assert!(error.contains("versione non supportata"));
    }
}
