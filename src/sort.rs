//! Sorting shared by the corrections, tests and grades views.

use crate::materiale::{Cohort, Manifest, State, Test};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    #[default]
    NameAsc,
    NameDesc,
    DateAsc,
    DateDesc,
    GradeAsc,
    GradeDesc,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SortState {
    pub left: SortMode,
    pub right: SortMode,
}

#[derive(Debug, Clone, Copy)]
pub struct SortOption {
    pub mode: SortMode,
    pub key: &'static str,
    pub label: &'static str,
}

impl SortMode {
    pub fn key(self) -> &'static str {
        match self {
            SortMode::NameAsc => "n",
            SortMode::NameDesc => "N",
            SortMode::DateAsc => "d",
            SortMode::DateDesc => "D",
            SortMode::GradeAsc => "g",
            SortMode::GradeDesc => "G",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortMode::NameAsc => "name ascending",
            SortMode::NameDesc => "name descending",
            SortMode::DateAsc => "date ascending",
            SortMode::DateDesc => "date descending",
            SortMode::GradeAsc => "grade ascending",
            SortMode::GradeDesc => "grade descending",
        }
    }
}

/// Sort methods that make sense for the focused list.
pub fn sort_options(mode: crate::app::Mode, focus: crate::app::Focus) -> Vec<SortOption> {
    let mut options = vec![
        SortOption {
            mode: SortMode::NameAsc,
            key: "n",
            label: "name ascending",
        },
        SortOption {
            mode: SortMode::NameDesc,
            key: "N",
            label: "name descending",
        },
    ];
    // Only cohorts carry a manifest date.
    if mode == crate::app::Mode::Corrections && focus == crate::app::Focus::Left {
        options.push(SortOption {
            mode: SortMode::DateAsc,
            key: "d",
            label: "date ascending",
        });
        options.push(SortOption {
            mode: SortMode::DateDesc,
            key: "D",
            label: "date descending",
        });
    }
    if focus == crate::app::Focus::Right {
        options.push(SortOption {
            mode: SortMode::GradeAsc,
            key: "g",
            label: "grade ascending",
        });
        options.push(SortOption {
            mode: SortMode::GradeDesc,
            key: "G",
            label: "grade descending",
        });
    }
    options
}

pub fn cohort_order(state: &State, mode: SortMode) -> Vec<usize> {
    let mut order: Vec<usize> = (0..state.cohorts.len()).collect();
    order.sort_by(|&left, &right| {
        let a = &state.cohorts[left];
        let b = &state.cohorts[right];
        compare_by_mode(
            mode,
            &cohort_name(a),
            &cohort_name(b),
            &manifest_date(a.manifest.as_ref()),
            &manifest_date(b.manifest.as_ref()),
            None,
            None,
        )
    });
    order
}

pub fn test_order(state: &State, mode: SortMode) -> Vec<usize> {
    let mut order: Vec<usize> = (0..state.tests.len()).collect();
    order.sort_by(|&left, &right| {
        compare_by_mode(
            mode,
            &state.tests[left].name,
            &state.tests[right].name,
            "",
            "",
            None,
            None,
        )
    });
    order
}

/// Students with a correction come first, then answers-only entries.
pub fn student_order(cohort: &Cohort, mode: SortMode) -> Vec<usize> {
    let mut groups: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    for (index, student) in cohort.students.iter().enumerate() {
        if student.has_correction {
            groups[0].push(index);
        } else {
            groups[1].push(index);
        }
    }
    let date = manifest_date(cohort.manifest.as_ref());
    let mut order = Vec::with_capacity(cohort.students.len());
    for mut group in groups {
        group.sort_by(|&left, &right| {
            let a = &cohort.students[left];
            let b = &cohort.students[right];
            compare_by_mode(
                mode,
                &a.display_name,
                &b.display_name,
                &date,
                &date,
                a.grade,
                b.grade,
            )
        });
        order.extend(group);
    }
    order
}

/// Attempts keep their via/class/cohort grouping and are sorted inside it.
pub fn attempt_order(state: &State, test: &Test, mode: SortMode) -> Vec<usize> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_index = std::collections::HashMap::new();
    for (index, attempt) in test.attempts.iter().enumerate() {
        let key = format!("{}\0{}\0{}", attempt.via, attempt.class, attempt.cohort);
        let position = *group_index.entry(key).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[position].push(index);
    }

    let mut order = Vec::with_capacity(test.attempts.len());
    for mut group in groups {
        group.sort_by(|&left, &right| {
            let a = &test.attempts[left];
            let b = &test.attempts[right];
            compare_by_mode(
                mode,
                &a.display_name,
                &b.display_name,
                &cohort_date(state, &a.class, &a.cohort),
                &cohort_date(state, &b.class, &b.cohort),
                a.grade,
                b.grade,
            )
        });
        order.extend(group);
    }
    order
}

pub fn cohort_name(cohort: &Cohort) -> String {
    format!("{} / {}", cohort.class, cohort.name)
}

pub fn manifest_date(manifest: Option<&Manifest>) -> String {
    manifest
        .and_then(|manifest| manifest.date.clone())
        .unwrap_or_default()
}

pub fn cohort_date(state: &State, class: &str, cohort: &str) -> String {
    state
        .cohorts
        .iter()
        .find(|item| item.class == class && item.name == cohort)
        .map(|item| manifest_date(item.manifest.as_ref()))
        .unwrap_or_default()
}

pub fn compare_by_mode(
    mode: SortMode,
    name_a: &str,
    name_b: &str,
    date_a: &str,
    date_b: &str,
    grade_a: Option<f64>,
    grade_b: Option<f64>,
) -> Ordering {
    let comparison = match mode {
        SortMode::NameDesc => compare_name(name_a, name_b, true),
        SortMode::DateAsc => compare_date(date_a, date_b, false),
        SortMode::DateDesc => compare_date(date_a, date_b, true),
        SortMode::GradeAsc => compare_grade(grade_a, grade_b, false),
        SortMode::GradeDesc => compare_grade(grade_a, grade_b, true),
        SortMode::NameAsc => compare_name(name_a, name_b, false),
    };
    if comparison == Ordering::Equal {
        compare_name(name_a, name_b, false)
    } else {
        comparison
    }
}

fn compare_name(a: &str, b: &str, descending: bool) -> Ordering {
    let order = a.to_lowercase().cmp(&b.to_lowercase());
    if descending { order.reverse() } else { order }
}

fn compare_date(a: &str, b: &str, descending: bool) -> Ordering {
    let left = parse_date(a);
    let right = parse_date(b);
    match (left, right) {
        (None, None) => Ordering::Equal,
        // Entries without a date always go last.
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => {
            let order = left.cmp(&right);
            if descending { order.reverse() } else { order }
        }
    }
}

fn compare_grade(a: Option<f64>, b: Option<f64>, descending: bool) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        // Entries without a grade always go last.
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => {
            let order = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if descending { order.reverse() } else { order }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimpleDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl SimpleDate {
    pub fn format_month(&self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }
}

/// Parse ISO, Italian numeric and Italian month-name dates. The same formats
/// are accepted by the TUI.
pub fn parse_date(value: &str) -> Option<SimpleDate> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }

    if let Some(parsed) = parse_iso(value) {
        return Some(parsed);
    }
    if let Some(parsed) = parse_numeric(value) {
        return Some(parsed);
    }

    let fields: Vec<&str> = value.split_whitespace().collect();
    if fields.len() < 3 {
        return None;
    }
    let day = fields[0].parse::<u32>().ok()?;
    let month_name = fields[1].trim_end_matches('.').to_lowercase();
    let month = italian_month(&month_name)?;
    let year = fields[2].parse::<i32>().ok()?;
    Some(SimpleDate { year, month, day })
}

fn parse_iso(value: &str) -> Option<SimpleDate> {
    let mut parts = value.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SimpleDate { year, month, day })
}

fn parse_numeric(value: &str) -> Option<SimpleDate> {
    let parts: Vec<&str> = value.split('/').collect();
    if parts.len() != 3 {
        return None;
    }
    let day = parts[0].parse::<u32>().ok()?;
    let month = parts[1].parse::<u32>().ok()?;
    let year = parts[2].parse::<i32>().ok()?;
    Some(SimpleDate { year, month, day })
}

pub fn italian_month(name: &str) -> Option<u32> {
    Some(match name {
        "gennaio" | "gen" => 1,
        "febbraio" | "feb" => 2,
        "marzo" | "mar" => 3,
        "aprile" | "apr" => 4,
        "maggio" | "mag" => 5,
        "giugno" | "giu" => 6,
        "luglio" | "lug" => 7,
        "agosto" | "ago" => 8,
        "settembre" | "set" => 9,
        "ottobre" | "ott" => 10,
        "novembre" | "nov" => 11,
        "dicembre" | "dic" => 12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_dates() {
        assert_eq!(
            parse_date("2025-03-07"),
            Some(SimpleDate {
                year: 2025,
                month: 3,
                day: 7
            })
        );
        assert_eq!(
            parse_date("7/3/2025"),
            Some(SimpleDate {
                year: 2025,
                month: 3,
                day: 7
            })
        );
        assert_eq!(
            parse_date("7 marzo 2025"),
            Some(SimpleDate {
                year: 2025,
                month: 3,
                day: 7
            })
        );
        assert_eq!(parse_date(""), None);
    }

    #[test]
    fn missing_dates_sort_last() {
        assert_eq!(compare_date("", "2025-01-01", false), Ordering::Greater);
        assert_eq!(compare_date("2025-01-01", "", false), Ordering::Less);
    }
}
