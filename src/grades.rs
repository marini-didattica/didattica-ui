//! Grade calendar model and grading helpers.
//!
//! This mirrors `materiale/scripts` and the TUI: a score is compressed onto the
//! configured grade range, while an explicit grade in a correction is used as a
//! fallback.

use crate::materiale::{Attempt, Set, State, Test};
use crate::sort::{SimpleDate, manifest_date, parse_date};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct GradeEvent {
    pub class: String,
    pub cohort: String,
    pub student_slug: String,
    pub student_name: String,
    pub test_name: String,
    pub set: String,
    pub date: String,
    pub grade: f64,
    pub grade_converted: f64,
    pub has_grade: bool,
    pub lode: bool,
    pub is_override: bool,
    pub count_in_stats: bool,
    pub grade_adjusted: String,
    pub grade_override: bool,
    pub grade_override_reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct GradeStudentData {
    pub slug: String,
    pub name: String,
    pub events: HashMap<String, Vec<GradeEvent>>,
}

#[derive(Debug, Clone, Default)]
pub struct GradeMonth {
    pub key: String,
    pub label: String,
    pub has_events: bool,
}

#[derive(Debug, Clone, Default)]
pub struct GradeCohortInfo {
    pub name: String,
    pub key: String,
    pub main_test: String,
    pub date: String,
    pub color_index: usize,
}

#[derive(Debug, Clone, Default)]
pub struct GradeMonthCohort {
    pub key: String,
    pub color_index: usize,
    pub slots: usize,
}

#[derive(Debug, Clone, Default)]
pub struct GradeClassData {
    pub name: String,
    pub cohorts: Vec<GradeCohortInfo>,
    pub students: Vec<GradeStudentData>,
    pub months: Vec<GradeMonth>,
    pub all_months: Vec<GradeMonth>,
    pub month_cohorts: HashMap<String, Vec<GradeMonthCohort>>,
}

#[derive(Debug, Clone, Default)]
pub struct GradeData {
    pub classes: Vec<GradeClassData>,
    pub cohorts: HashMap<String, GradeCohortInfo>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GradeStats {
    pub count: usize,
    pub average: f64,
    pub std_dev: f64,
    pub min: f64,
    pub max: f64,
    pub failing: usize,
    pub lode: usize,
}

const SHORT_MONTHS: [&str; 12] = [
    "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
];

pub fn cohort_key(class: &str, name: &str) -> String {
    format!("{class}\0{name}")
}

#[derive(Default)]
struct ClassBuilder {
    name: String,
    cohorts: Vec<GradeCohortInfo>,
    students: HashMap<String, GradeStudentData>,
    months: HashMap<String, GradeMonth>,
    first_date: Option<SimpleDate>,
    last_date: Option<SimpleDate>,
    has_unknown: bool,
}

impl ClassBuilder {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            ..Self::default()
        }
    }
}

impl GradeData {
    pub fn build(state: &State) -> Self {
        let mut data = Self::default();
        let mut builders: BTreeMap<String, ClassBuilder> = BTreeMap::new();

        let mut cohort_keys: Vec<String> = state
            .cohorts
            .iter()
            .map(|cohort| cohort_key(&cohort.class, &cohort.name))
            .collect();
        cohort_keys.sort();
        let color_index: HashMap<String, usize> = cohort_keys
            .into_iter()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();

        for cohort in &state.cohorts {
            let key = cohort_key(&cohort.class, &cohort.name);
            let info = GradeCohortInfo {
                name: cohort.name.clone(),
                key: key.clone(),
                main_test: cohort.test_name.clone().unwrap_or_default(),
                date: manifest_date(cohort.manifest.as_ref()),
                color_index: *color_index.get(&key).unwrap_or(&0),
            };
            data.cohorts.insert(key, info.clone());

            let builder = builders
                .entry(cohort.class.clone())
                .or_insert_with(|| ClassBuilder::new(&cohort.class));
            builder.cohorts.push(info);
            for student in &cohort.students {
                let entry = builder
                    .students
                    .entry(student.slug.clone())
                    .or_insert_with(|| GradeStudentData {
                        slug: student.slug.clone(),
                        name: student.display_name.clone(),
                        events: HashMap::new(),
                    });
                if entry.name.is_empty() {
                    entry.name = student.display_name.clone();
                }
            }
        }

        let cohort_ranges: HashMap<String, (f64, f64)> = state
            .cohorts
            .iter()
            .map(|cohort| {
                let (minimum, maximum) = match &cohort.manifest {
                    Some(manifest) => manifest_grade_range(manifest),
                    None => (3.0, 10.0),
                };
                (cohort_key(&cohort.class, &cohort.name), (minimum, maximum))
            })
            .collect();

        let mut seen_events: HashSet<String> = HashSet::new();
        for test in &state.tests {
            for attempt in &test.attempts {
                let key = cohort_key(&attempt.class, &attempt.cohort);
                let cohort_info = data
                    .cohorts
                    .entry(key.clone())
                    .or_insert_with(|| GradeCohortInfo {
                        name: attempt.cohort.clone(),
                        key: key.clone(),
                        color_index: 0,
                        ..GradeCohortInfo::default()
                    })
                    .clone();

                let builder = builders
                    .entry(attempt.class.clone())
                    .or_insert_with(|| ClassBuilder::new(&attempt.class));
                if !builder
                    .cohorts
                    .iter()
                    .any(|cohort| cohort.key == cohort_info.key)
                {
                    builder.cohorts.push(cohort_info.clone());
                }

                let event_key = format!(
                    "{}\0{}\0{}\0{}\0{}",
                    attempt.class,
                    attempt.cohort,
                    attempt.slug,
                    test.name,
                    attempt.set.clone().unwrap_or_default()
                );
                if !seen_events.insert(event_key) {
                    continue;
                }

                let student = builder
                    .students
                    .entry(attempt.slug.clone())
                    .or_insert_with(|| GradeStudentData {
                        slug: attempt.slug.clone(),
                        name: attempt.display_name.clone(),
                        events: HashMap::new(),
                    });
                if student.name.is_empty() {
                    student.name = attempt.display_name.clone();
                }

                let set = find_set(test, attempt.set.as_deref().unwrap_or_default());
                let base = attempt_grade_base(attempt, set);
                let (minimum, maximum) = cohort_ranges
                    .get(&cohort_key(&attempt.class, &attempt.cohort))
                    .copied()
                    .unwrap_or((3.0, 10.0));
                let (grade, has_grade) = normalize_attempt_grade(attempt, base, minimum, maximum);
                let month = month_from_date(&cohort_info.date);
                let event = GradeEvent {
                    class: attempt.class.clone(),
                    cohort: attempt.cohort.clone(),
                    student_slug: attempt.slug.clone(),
                    student_name: attempt.display_name.clone(),
                    test_name: test.name.clone(),
                    set: attempt.set.clone().unwrap_or_default(),
                    date: cohort_info.date.clone(),
                    grade,
                    grade_converted: attempt.grade_converted.unwrap_or(grade),
                    has_grade,
                    lode: attempt.lode.unwrap_or(false),
                    is_override: attempt.test_override
                        || attempt.via == "override"
                        || (!cohort_info.main_test.is_empty()
                            && test.name != cohort_info.main_test),
                    count_in_stats: attempt.count_in_stats,
                    grade_adjusted: attempt.grade_adjusted.clone().unwrap_or_default(),
                    grade_override: attempt.grade_override,
                    grade_override_reason: attempt
                        .grade_override_reason
                        .clone()
                        .unwrap_or_default(),
                };

                builder.months.insert(
                    month.key.clone(),
                    GradeMonth {
                        key: month.key.clone(),
                        label: month.label.clone(),
                        has_events: true,
                    },
                );
                if month.key == "unknown" {
                    builder.has_unknown = true;
                } else if let Some(parsed) = parse_date(&cohort_info.date) {
                    if builder.first_date.is_none_or(|first| parsed < first) {
                        builder.first_date = Some(parsed);
                    }
                    if builder.last_date.is_none_or(|last| parsed > last) {
                        builder.last_date = Some(parsed);
                    }
                }

                student.events.entry(month.key).or_default().push(event);
            }
        }

        for (name, builder) in builders {
            let mut class = GradeClassData {
                name: builder.name,
                cohorts: builder.cohorts,
                month_cohorts: HashMap::new(),
                ..GradeClassData::default()
            };
            class.cohorts.sort_by_key(|a| a.name.to_lowercase());

            class.months = builder.months.values().cloned().collect();
            class.months.sort_by(|a, b| a.key.cmp(&b.key));
            class.all_months = month_range(
                builder.first_date,
                builder.last_date,
                builder.has_unknown,
                &class.months,
            );

            for student in builder.students.into_values() {
                let mut student = student;
                for events in student.events.values_mut() {
                    events.sort_by(|a, b| {
                        let left = cohort_key(&a.class, &a.cohort);
                        let right = cohort_key(&b.class, &b.cohort);
                        left.cmp(&right).then_with(|| a.test_name.cmp(&b.test_name))
                    });
                }
                class.students.push(student);
            }
            class.students.sort_by_key(|a| a.name.to_lowercase());

            let color_by_cohort: HashMap<String, usize> = class
                .cohorts
                .iter()
                .map(|cohort| (cohort.key.clone(), cohort.color_index))
                .collect();

            for month_key in builder.months.keys() {
                let mut slots_by_cohort: HashMap<String, usize> = HashMap::new();
                for student in &class.students {
                    let mut counts: HashMap<String, usize> = HashMap::new();
                    for event in student.events.get(month_key).into_iter().flatten() {
                        *counts
                            .entry(cohort_key(&event.class, &event.cohort))
                            .or_default() += 1;
                    }
                    for (key, count) in counts {
                        let slots = slots_by_cohort.entry(key).or_default();
                        *slots = (*slots).max(count);
                    }
                }
                let mut keys: Vec<String> = slots_by_cohort.keys().cloned().collect();
                keys.sort();
                let cohorts = keys
                    .into_iter()
                    .map(|key| GradeMonthCohort {
                        color_index: *color_by_cohort.get(&key).unwrap_or(&0),
                        slots: slots_by_cohort[&key],
                        key,
                    })
                    .collect();
                class.month_cohorts.insert(month_key.clone(), cohorts);
            }

            data.classes.push(class);
            let _ = name;
        }

        data.classes.sort_by(|a, b| a.name.cmp(&b.name));
        data
    }

    pub fn class(&self, index: usize) -> Option<&GradeClassData> {
        self.classes.get(index)
    }

    pub fn class_index(&self, name: &str) -> Option<usize> {
        self.classes.iter().position(|class| class.name == name)
    }
}

pub fn grade_months(class: &GradeClassData, show_empty: bool) -> &[GradeMonth] {
    if show_empty {
        &class.all_months
    } else {
        &class.months
    }
}

pub fn grade_events<'a>(student: &'a GradeStudentData, month_key: &str) -> &'a [GradeEvent] {
    student
        .events
        .get(month_key)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn month_range(
    first_date: Option<SimpleDate>,
    last_date: Option<SimpleDate>,
    has_unknown: bool,
    event_months: &[GradeMonth],
) -> Vec<GradeMonth> {
    let mut months = Vec::new();
    if let (Some(first), Some(last)) = (first_date, last_date) {
        let mut year = first.year;
        let mut month = first.month;
        loop {
            let key = format!("{year:04}-{month:02}");
            months.push(GradeMonth {
                key: key.clone(),
                label: month_label(year, month),
                has_events: has_month(event_months, &key),
            });
            if year == last.year && month == last.month {
                break;
            }
            month += 1;
            if month > 12 {
                month = 1;
                year += 1;
            }
        }
    }
    if has_unknown {
        months.push(GradeMonth {
            key: "unknown".to_string(),
            label: "—".to_string(),
            has_events: has_month(event_months, "unknown"),
        });
    }
    if months.is_empty() {
        return event_months.to_vec();
    }
    months
}

fn has_month(months: &[GradeMonth], key: &str) -> bool {
    months
        .iter()
        .any(|month| month.key == key && month.has_events)
}

fn month_from_date(date: &str) -> GradeMonth {
    let Some(parsed) = parse_date(date) else {
        return GradeMonth {
            key: "unknown".to_string(),
            label: "—".to_string(),
            has_events: false,
        };
    };
    GradeMonth {
        key: parsed.format_month(),
        label: month_label(parsed.year, parsed.month),
        has_events: true,
    }
}

fn month_label(year: i32, month: u32) -> String {
    let index = month.saturating_sub(1) as usize;
    SHORT_MONTHS.get(index).map_or_else(
        || format!("{year:04}-{month:02}"),
        |name| format!("{name} {year}"),
    )
}

fn find_set<'a>(test: &'a Test, name: &str) -> Option<&'a Set> {
    if let Some(set) = test.sets.iter().find(|set| set.name == name) {
        return Some(set);
    }
    if test.sets.len() == 1 {
        return test.sets.first();
    }
    None
}

fn attempt_grade_base(attempt: &Attempt, set: Option<&Set>) -> f64 {
    if let Some(set) = set
        && set.laude_threshold > 0.0
    {
        return set.laude_threshold;
    }
    match attempt.max_points {
        Some(points) if points > 0.0 => points,
        _ => 0.0,
    }
}

pub fn manifest_grade_range(manifest: &crate::materiale::Manifest) -> (f64, f64) {
    let mut minimum = 3.0;
    let mut maximum = 10.0;
    if manifest.grade_range_max > 0.0 {
        minimum = manifest.grade_range_min;
        maximum = manifest.grade_range_max;
    }
    if maximum <= minimum {
        maximum = minimum + 1.0;
    }
    (minimum, maximum)
}

/// 0..base is compressed linearly onto grade-range-min..grade-range-max;
/// scores above the base are capped at grade-range-max.
pub fn normalize_grade(total: Option<f64>, base: f64, minimum: f64, maximum: f64) -> Option<f64> {
    let total = total?;
    if base <= 0.0 {
        return None;
    }
    let value = total.clamp(0.0, base);
    Some(minimum + (value / base) * (maximum - minimum))
}

fn normalize_attempt_grade(
    attempt: &Attempt,
    base: f64,
    minimum: f64,
    maximum: f64,
) -> (f64, bool) {
    // The snapshot already contains the final grade: it applies the manifest
    // hard bounds and any roster override on top of the conversion.
    if let Some(grade) = attempt.grade {
        return (grade, true);
    }
    match normalize_grade(attempt.total, base, minimum, maximum) {
        Some(grade) => (grade, true),
        None => (0.0, false),
    }
}

pub fn compute_stats(events: &[GradeEvent]) -> GradeStats {
    let values: Vec<f64> = events
        .iter()
        .filter(|event| event.has_grade && event.count_in_stats)
        .map(|event| event.grade)
        .collect();
    let mut stats = GradeStats {
        failing: events
            .iter()
            .filter(|event| event.has_grade && event.count_in_stats && event.grade < 6.0)
            .count(),
        lode: events
            .iter()
            .filter(|event| event.count_in_stats && event.lode)
            .count(),
        ..GradeStats::default()
    };
    let Some(&first) = values.first() else {
        return stats;
    };
    stats.count = values.len();
    stats.min = first;
    stats.max = first;
    let mut sum = 0.0;
    for value in &values {
        sum += value;
        stats.min = stats.min.min(*value);
        stats.max = stats.max.max(*value);
    }
    stats.average = sum / values.len() as f64;
    if values.len() > 1 {
        let sum_squares: f64 = values
            .iter()
            .map(|value| (value - stats.average).powi(2))
            .sum();
        stats.std_dev = (sum_squares / values.len() as f64).sqrt();
    }
    stats
}

pub fn format_grade_value(value: f64) -> String {
    let text = format!("{value:.1}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn format_stat(value: f64) -> String {
    format!("{value:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compresses_scores() {
        assert_eq!(normalize_grade(Some(5.0), 10.0, 3.0, 10.0), Some(6.5));
        assert_eq!(normalize_grade(Some(11.0), 10.0, 3.0, 10.0), Some(10.0));
        assert_eq!(normalize_grade(None, 10.0, 3.0, 10.0), None);
    }

    #[test]
    fn computes_stats() {
        let events = vec![
            GradeEvent {
                grade: 8.0,
                has_grade: true,
                count_in_stats: true,
                ..GradeEvent::default()
            },
            GradeEvent {
                grade: 4.0,
                has_grade: true,
                count_in_stats: true,
                ..GradeEvent::default()
            },
            GradeEvent::default(),
        ];
        let stats = compute_stats(&events);
        assert_eq!(stats.count, 2);
        assert_eq!(stats.average, 6.0);
        assert_eq!(stats.failing, 1);
        assert_eq!(stats.min, 4.0);
        assert_eq!(stats.max, 8.0);
    }

    #[test]
    fn builds_months_and_events() {
        let json = include_str!("../tests/fixtures/state.json");
        let state: State = serde_json::from_str(json).unwrap();
        let data = GradeData::build(&state);
        assert!(!data.classes.is_empty());
        let class = &data.classes[0];
        assert!(!class.months.is_empty());
        assert!(!class.students.is_empty());
    }
}
