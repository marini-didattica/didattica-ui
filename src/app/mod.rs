//! Application state, navigation and command dispatch.

mod actions;
mod help;
mod keys;
mod render;

use crate::config::Config;
use crate::fuzzy::fuzzy_score;
use crate::grades::{self, GradeClassData, GradeData, GradeEvent, GradeMonth, GradeMonthCohort};
use crate::materiale::{Attempt, Cohort, State, Student, Test};
use crate::runner::Runner;
use crate::sort::{self, SortMode, SortState};
use gpui::{FocusHandle, ScrollHandle};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Corrections,
    Tests,
    Grades,
}

impl Mode {
    pub fn title(self) -> &'static str {
        match self {
            Mode::Corrections => "corrections",
            Mode::Tests => "tests",
            Mode::Grades => "grades",
        }
    }

    pub fn digit(self) -> &'static str {
        match self {
            Mode::Corrections => "1",
            Mode::Tests => "2",
            Mode::Grades => "3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Left,
    Right,
}

impl Focus {
    pub fn title(self) -> &'static str {
        match self {
            Focus::Left => "left",
            Focus::Right => "right",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub mode: Mode,
    pub cohort_class: String,
    pub cohort_name: String,
    pub test_name: String,
    pub student_slug: String,
    pub student_cohort: String,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            mode: Mode::Corrections,
            cohort_class: String::new(),
            cohort_name: String::new(),
            test_name: String::new(),
            student_slug: String::new(),
            student_cohort: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Location {
    pub selection: Selection,
    pub focus: Focus,
}

#[derive(Debug, Clone, Default)]
pub struct Overlay {
    pub title: String,
    pub lines: Vec<String>,
    pub edit_path: Option<String>,
    pub is_error: bool,
    pub offset: usize,
    pub scroll: ScrollHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    CompileTest,
    Sort,
}

#[derive(Debug, Clone)]
pub struct PickerItem {
    pub label: String,
    pub set: String,
    pub source: String,
    pub sort: Option<SortMode>,
}

#[derive(Debug, Clone)]
pub struct Picker {
    pub title: String,
    pub kind: PickerKind,
    pub items: Vec<PickerItem>,
    pub cursor: usize,
    pub target: Focus,
    pub test_name: String,
    pub scroll: ScrollHandle,
}

#[derive(Debug, Clone, Default)]
pub struct Finder {
    pub target: Focus,
    pub query: String,
    pub matches: Vec<usize>,
    pub cursor: usize,
    pub scroll: ScrollHandle,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GradeCursor {
    pub class: usize,
    pub row: usize,
    pub month: usize,
    pub card: usize,
}

#[derive(Debug, Clone, Default)]
pub struct FinderEntry {
    pub position: usize,
    pub label: String,
    pub search: String,
}

pub struct DidatticaApp {
    pub cfg: Config,
    pub root: PathBuf,
    pub runner: Runner,

    pub state: Arc<State>,
    pub grade_data: Option<Arc<GradeData>>,
    pub loaded: bool,
    pub load_err: Option<String>,
    pub loading: bool,
    pub load_serial: u64,

    pub mode: Mode,
    pub focus: Focus,
    pub left_cursor: usize,
    pub right_cursor: usize,

    pub pending_g: bool,
    pub status: String,
    pub status_err: bool,

    pub overlay: Option<Overlay>,
    pub picker: Option<Picker>,
    pub finder: Option<Finder>,
    pub pending_edit: Option<String>,

    pub correction_sort: SortState,
    pub test_sort: SortState,

    pub grades: GradeCursor,
    pub grades_panel_open: bool,
    pub grades_show_empty: bool,

    pub history_back: Vec<Location>,
    pub history_forward: Vec<Location>,

    pub focus_handle: FocusHandle,
    pub left_scroll: ScrollHandle,
    pub right_scroll: ScrollHandle,
    pub grades_scroll: ScrollHandle,

    pub last_wheel_at: Option<Instant>,
    pub last_wheel_dir: i32,
}

impl DidatticaApp {
    pub fn new(cfg: Config, root: PathBuf, runner: Runner, cx: &mut gpui::Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        Self {
            cfg,
            root,
            runner,
            state: Arc::new(State::default()),
            grade_data: None,
            loaded: false,
            load_err: None,
            loading: false,
            load_serial: 0,
            mode: Mode::Corrections,
            focus: Focus::Left,
            left_cursor: 0,
            right_cursor: 0,
            pending_g: false,
            status: "loading…".to_string(),
            status_err: false,
            overlay: None,
            picker: None,
            finder: None,
            pending_edit: None,
            correction_sort: SortState::default(),
            test_sort: SortState::default(),
            grades: GradeCursor::default(),
            grades_panel_open: true,
            grades_show_empty: true,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            focus_handle,
            left_scroll: ScrollHandle::new(),
            right_scroll: ScrollHandle::new(),
            grades_scroll: ScrollHandle::new(),
            last_wheel_at: None,
            last_wheel_dir: 0,
        }
    }

    pub fn set_status(&mut self, message: impl Into<String>, is_err: bool) {
        self.status = message.into();
        self.status_err = is_err;
    }

    pub fn clear_status(&mut self) {
        self.status.clear();
        self.status_err = false;
    }

    // ------------------------------------------------------------------
    // Corrections / tests navigation
    // ------------------------------------------------------------------

    pub fn current_selection(&self) -> Selection {
        let mut selection = Selection {
            mode: self.mode,
            ..Selection::default()
        };
        match self.mode {
            Mode::Corrections => {
                if let Some(cohort) = self.selected_cohort() {
                    selection.cohort_class = cohort.class.clone();
                    selection.cohort_name = cohort.name.clone();
                    if let Some(student) = self.selected_student() {
                        selection.student_slug = student.slug.clone();
                        selection.student_cohort = student.cohort.clone();
                    }
                }
            }
            Mode::Tests => {
                if let Some(test) = self.selected_test() {
                    selection.test_name = test.name.clone();
                    if let Some(attempt) = self.selected_attempt() {
                        selection.student_slug = attempt.slug.clone();
                        selection.student_cohort = attempt.cohort.clone();
                    }
                }
            }
            Mode::Grades => {
                if let Some(class) = self.selected_grade_class() {
                    selection.cohort_class = class.name.clone();
                }
                if let Some(student) = self.selected_grade_student() {
                    selection.student_slug = student.slug.clone();
                }
                if let Some(event) = self.selected_grade_event() {
                    selection.test_name = event.test_name;
                    selection.student_cohort = event.cohort.clone();
                    selection.cohort_name = event.cohort;
                }
            }
        }
        selection
    }

    pub fn current_location(&self) -> Location {
        Location {
            selection: self.current_selection(),
            focus: self.focus,
        }
    }

    pub fn push_history(&mut self) {
        let current = self.current_location();
        if let Some(last) = self.history_back.last()
            && last.selection == current.selection
            && last.focus == current.focus
        {
            self.history_forward.clear();
            return;
        }
        self.history_back.push(current);
        self.history_forward.clear();
    }

    pub fn apply_location(&mut self, location: Location) {
        self.restore_selection(location.selection);
        self.focus = location.focus;
        self.clamp_cursors();
    }

    pub fn go_back(&mut self) -> bool {
        let Some(location) = self.history_back.pop() else {
            return false;
        };
        self.history_forward.push(self.current_location());
        self.apply_location(location);
        true
    }

    pub fn go_forward(&mut self) -> bool {
        let Some(location) = self.history_forward.pop() else {
            return false;
        };
        self.history_back.push(self.current_location());
        self.apply_location(location);
        true
    }

    pub fn restore_selection(&mut self, selection: Selection) {
        if selection.mode == Mode::Grades {
            self.restore_grade_selection(selection);
            return;
        }
        if selection.mode == Mode::Tests {
            self.mode = Mode::Tests;
            if let Some(index) = self.test_index(&selection.test_name) {
                self.left_cursor = index;
            }
            self.clamp_cursors();
            if let Some(index) =
                self.attempt_index(&selection.student_slug, &selection.student_cohort)
            {
                self.right_cursor = index;
            }
            return;
        }

        self.mode = Mode::Corrections;
        if let Some(index) = self.cohort_index(&selection.cohort_class, &selection.cohort_name) {
            self.left_cursor = index;
        }
        self.clamp_cursors();
        if let Some(index) = self.student_index(&selection.student_slug, &selection.student_cohort)
        {
            self.right_cursor = index;
        }
    }

    pub fn cohort_order(&self) -> Vec<usize> {
        sort::cohort_order(&self.state, self.correction_sort.left)
    }

    pub fn test_order(&self) -> Vec<usize> {
        sort::test_order(&self.state, self.test_sort.left)
    }

    pub fn student_order(&self) -> Vec<usize> {
        self.selected_cohort()
            .map(|cohort| sort::student_order(cohort, self.correction_sort.right))
            .unwrap_or_default()
    }

    pub fn attempt_order(&self) -> Vec<usize> {
        self.selected_test()
            .map(|test| sort::attempt_order(&self.state, test, self.test_sort.right))
            .unwrap_or_default()
    }

    pub fn left_count(&self) -> usize {
        match self.mode {
            Mode::Tests => self.state.tests.len(),
            _ => self.state.cohorts.len(),
        }
    }

    pub fn right_count(&self) -> usize {
        match self.mode {
            Mode::Tests => self.attempt_order().len(),
            _ => self.student_order().len(),
        }
    }

    pub fn cohort_at(&self, position: usize) -> Option<&Cohort> {
        self.cohort_order()
            .get(position)
            .and_then(|index| self.state.cohorts.get(*index))
    }

    pub fn test_at(&self, position: usize) -> Option<&Test> {
        self.test_order()
            .get(position)
            .and_then(|index| self.state.tests.get(*index))
    }

    pub fn student_at(&self, position: usize) -> Option<&Student> {
        let cohort = self.selected_cohort()?;
        self.student_order()
            .get(position)
            .and_then(|index| cohort.students.get(*index))
    }

    pub fn attempt_at(&self, position: usize) -> Option<&Attempt> {
        let test = self.selected_test()?;
        self.attempt_order()
            .get(position)
            .and_then(|index| test.attempts.get(*index))
    }

    pub fn selected_cohort(&self) -> Option<&Cohort> {
        if self.mode != Mode::Corrections {
            return None;
        }
        self.cohort_at(self.left_cursor)
    }

    pub fn selected_test(&self) -> Option<&Test> {
        if self.mode != Mode::Tests {
            return None;
        }
        self.test_at(self.left_cursor)
    }

    pub fn selected_student(&self) -> Option<&Student> {
        self.student_at(self.right_cursor)
    }

    pub fn selected_attempt(&self) -> Option<&Attempt> {
        self.attempt_at(self.right_cursor)
    }

    pub fn test_by_name(&self, name: &str) -> Option<&Test> {
        self.state.tests.iter().find(|test| test.name == name)
    }

    pub fn cohort_index(&self, class: &str, name: &str) -> Option<usize> {
        self.cohort_order().into_iter().position(|index| {
            let cohort = &self.state.cohorts[index];
            cohort.class == class && cohort.name == name
        })
    }

    pub fn test_index(&self, name: &str) -> Option<usize> {
        self.test_order()
            .into_iter()
            .position(|index| self.state.tests[index].name == name)
    }

    pub fn student_index(&self, slug: &str, cohort: &str) -> Option<usize> {
        let selected = self.selected_cohort()?;
        self.student_order().into_iter().position(|index| {
            let student = &selected.students[index];
            student.slug == slug && student.cohort == cohort
        })
    }

    pub fn attempt_index(&self, slug: &str, cohort: &str) -> Option<usize> {
        let selected = self.selected_test()?;
        self.attempt_order().into_iter().position(|index| {
            let attempt = &selected.attempts[index];
            attempt.slug == slug && attempt.cohort == cohort
        })
    }

    pub fn clamp_cursors(&mut self) {
        let left_count = self.left_count();
        if self.left_cursor >= left_count {
            self.left_cursor = left_count.saturating_sub(1);
        }
        let right_count = self.right_count();
        if self.right_cursor >= right_count {
            self.right_cursor = right_count.saturating_sub(1);
        }
    }

    pub fn move_left(&mut self, delta: isize) {
        let next = self.left_cursor.saturating_add_signed(delta);
        let next = next.min(self.left_count().saturating_sub(1));
        if next != self.left_cursor {
            self.left_cursor = next;
            self.right_cursor = 0;
        }
    }

    pub fn move_right(&mut self, delta: isize) {
        let next = self.right_cursor.saturating_add_signed(delta);
        self.right_cursor = next.min(self.right_count().saturating_sub(1));
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.push_history();
        self.mode = mode;
        self.focus = Focus::Left;
        self.left_cursor = 0;
        self.right_cursor = 0;
        self.pending_g = false;
        if mode == Mode::Grades {
            self.clamp_grade_cursors();
        } else {
            self.clamp_cursors();
        }
        self.set_status(mode.title(), false);
    }

    pub fn switch_focus(&mut self) {
        self.push_history();
        self.focus = match self.focus {
            Focus::Left => Focus::Right,
            Focus::Right => Focus::Left,
        };
    }

    pub fn move_up(&mut self) {
        match self.focus {
            Focus::Left => self.move_left(-1),
            Focus::Right => self.move_right(-1),
        }
    }

    pub fn move_down(&mut self) {
        match self.focus {
            Focus::Left => self.move_left(1),
            Focus::Right => self.move_right(1),
        }
    }

    pub fn page_up(&mut self) {
        match self.focus {
            Focus::Left => self.move_left(-6),
            Focus::Right => self.move_right(-6),
        }
    }

    pub fn page_down(&mut self) {
        match self.focus {
            Focus::Left => self.move_left(6),
            Focus::Right => self.move_right(6),
        }
    }

    pub fn home(&mut self) {
        if self.focus == Focus::Left {
            self.left_cursor = 0;
            self.right_cursor = 0;
        } else {
            self.right_cursor = 0;
        }
    }

    pub fn end(&mut self) {
        if self.focus == Focus::Left {
            self.left_cursor = self.left_count().saturating_sub(1);
            self.right_cursor = 0;
        } else {
            self.right_cursor = self.right_count().saturating_sub(1);
        }
        self.clamp_cursors();
    }

    pub fn enter(&mut self, cx: &mut gpui::Context<Self>) {
        if self.focus == Focus::Left {
            if self.right_count() == 0 {
                self.set_status("no students in the right pane", false);
                return;
            }
            self.push_history();
            self.focus = Focus::Right;
            return;
        }
        self.open_correction(cx);
    }

    pub fn sort_for(&self, focus: Focus) -> SortMode {
        let state = if self.mode == Mode::Tests {
            self.test_sort
        } else {
            self.correction_sort
        };
        match focus {
            Focus::Left => state.left,
            Focus::Right => state.right,
        }
    }

    pub fn set_sort_for(&mut self, focus: Focus, mode: SortMode) {
        if self.mode == Mode::Tests {
            match focus {
                Focus::Left => self.test_sort.left = mode,
                Focus::Right => self.test_sort.right = mode,
            }
        } else {
            match focus {
                Focus::Left => self.correction_sort.left = mode,
                Focus::Right => self.correction_sort.right = mode,
            }
        }
    }

    pub fn apply_sort(&mut self, target: Focus, mode: SortMode) {
        let previous = self.current_selection();
        self.set_sort_for(target, mode);
        self.restore_selection(previous);
        self.focus = target;
        self.clamp_cursors();
        self.set_status(
            format!(
                "sort · {} · {}",
                self.context_name_for(target),
                mode.label()
            ),
            false,
        );
    }

    pub fn context_name(&self) -> String {
        self.context_name_for(self.focus)
    }

    pub fn context_name_for(&self, focus: Focus) -> String {
        match self.mode {
            Mode::Grades => "grades".to_string(),
            Mode::Tests => format!("tests · {}", focus.title()),
            Mode::Corrections => format!("corrections · {}", focus.title()),
        }
    }

    pub fn current_directory(&self) -> Option<(PathBuf, String)> {
        match self.mode {
            Mode::Tests => {
                if self.focus == Focus::Right
                    && let Some(attempt) = self.selected_attempt()
                {
                    return Some((
                        PathBuf::from(&attempt.cohort_dir),
                        format!("{}/{}", attempt.class, attempt.cohort),
                    ));
                }
                self.selected_test()
                    .map(|test| (PathBuf::from(&test.dir), test.name.clone()))
            }
            Mode::Grades => {
                let event = self.selected_grade_event()?;
                let cohort =
                    self.state.cohorts.iter().find(|cohort| {
                        cohort.class == event.class && cohort.name == event.cohort
                    })?;
                Some((
                    PathBuf::from(&cohort.dir),
                    format!("{}/{}", cohort.class, cohort.name),
                ))
            }
            Mode::Corrections => self.selected_cohort().map(|cohort| {
                (
                    PathBuf::from(&cohort.dir),
                    format!("{}/{}", cohort.class, cohort.name),
                )
            }),
        }
    }

    // ------------------------------------------------------------------
    // Finder
    // ------------------------------------------------------------------

    pub fn open_finder(&mut self) {
        let (cursor, target) = if self.mode == Mode::Grades {
            (self.grades.row, Focus::Right)
        } else if self.focus == Focus::Left {
            (self.left_cursor, Focus::Left)
        } else {
            (self.right_cursor, Focus::Right)
        };
        self.finder = Some(Finder {
            target,
            cursor,
            ..Finder::default()
        });
        self.refresh_finder(true);
    }

    pub fn refresh_finder(&mut self, keep_cursor: bool) {
        let Some(finder) = self.finder.as_ref() else {
            return;
        };
        let target = finder.target;
        let query = finder.query.trim().to_string();
        let entries = self.finder_entries(target);
        let matches = if query.is_empty() {
            entries.iter().map(|entry| entry.position).collect()
        } else {
            let mut scored: Vec<(usize, i64)> = Vec::new();
            for entry in &entries {
                if let Some(score) = fuzzy_score(&query, &entry.search) {
                    scored.push((entry.position, score));
                }
            }
            scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            scored.into_iter().map(|(position, _)| position).collect()
        };
        if let Some(finder) = self.finder.as_mut() {
            finder.matches = matches;
            if !keep_cursor {
                finder.cursor = 0;
            }
        }
        self.clamp_finder_cursor();
    }

    pub fn clamp_finder_cursor(&mut self) {
        let Some(finder) = self.finder.as_mut() else {
            return;
        };
        if finder.matches.is_empty() {
            finder.cursor = 0;
        } else {
            finder.cursor = finder.cursor.min(finder.matches.len() - 1);
        }
    }

    pub fn finder_entries(&self, target: Focus) -> Vec<FinderEntry> {
        let mut entries = Vec::new();
        if target == Focus::Left {
            match self.mode {
                Mode::Tests => {
                    for position in 0..self.left_count() {
                        if let Some(test) = self.test_at(position) {
                            entries.push(FinderEntry {
                                position,
                                label: test.name.clone(),
                                search: test.name.clone(),
                            });
                        }
                    }
                }
                _ => {
                    for position in 0..self.left_count() {
                        if let Some(cohort) = self.cohort_at(position) {
                            let label = format!("{} / {}", cohort.class, cohort.name);
                            entries.push(FinderEntry {
                                position,
                                search: label.clone(),
                                label,
                            });
                        }
                    }
                }
            }
            return entries;
        }

        if self.mode == Mode::Grades {
            let Some(class) = self.selected_grade_class() else {
                return entries;
            };
            for (position, student) in class.students.iter().enumerate() {
                entries.push(FinderEntry {
                    position,
                    label: format!("{} · {}", student.name, class.name),
                    search: format!("{} {} {}", student.name, student.slug, class.name),
                });
            }
            return entries;
        }

        match self.mode {
            Mode::Tests => {
                for position in 0..self.right_count() {
                    if let Some(attempt) = self.attempt_at(position) {
                        entries.push(FinderEntry {
                            position,
                            label: format!(
                                "{} · {}/{}",
                                attempt.display_name, attempt.class, attempt.cohort
                            ),
                            search: format!(
                                "{} {} {}/{}",
                                attempt.display_name, attempt.slug, attempt.class, attempt.cohort
                            ),
                        });
                    }
                }
            }
            _ => {
                for position in 0..self.right_count() {
                    if let Some(student) = self.student_at(position) {
                        entries.push(FinderEntry {
                            position,
                            label: format!(
                                "{} · {}/{}",
                                student.display_name, student.class, student.cohort
                            ),
                            search: format!(
                                "{} {} {}/{}",
                                student.display_name, student.slug, student.class, student.cohort
                            ),
                        });
                    }
                }
            }
        }
        entries
    }

    pub fn finder_label(&self, target: Focus, position: usize) -> String {
        self.finder_entries(target)
            .into_iter()
            .find(|entry| entry.position == position)
            .map(|entry| entry.label)
            .unwrap_or_default()
    }

    pub fn confirm_finder(&mut self) {
        let Some(finder) = self.finder.clone() else {
            return;
        };
        if finder.matches.is_empty() {
            self.set_status("no matches", false);
            return;
        }
        let Some(&position) = finder.matches.get(finder.cursor) else {
            return;
        };
        let label = self.finder_label(finder.target, position);
        self.push_history();
        self.finder = None;
        if self.mode == Mode::Grades {
            self.grades.row = position;
            self.grades.card = 0;
            self.clamp_grade_cursors();
            self.set_status(format!("jump · {label}"), false);
            return;
        }
        self.focus = finder.target;
        if finder.target == Focus::Left {
            self.left_cursor = position;
            self.right_cursor = 0;
        } else {
            self.right_cursor = position;
        }
        self.clamp_cursors();
        self.set_status(format!("jump · {label}"), false);
    }

    // ------------------------------------------------------------------
    // Grades
    // ------------------------------------------------------------------

    pub fn grade_data(&self) -> Option<&GradeData> {
        self.grade_data.as_deref()
    }

    pub fn selected_grade_class(&self) -> Option<&GradeClassData> {
        self.grade_data()?.class(self.grades.class)
    }

    pub fn selected_grade_student(&self) -> Option<&grades::GradeStudentData> {
        let class = self.selected_grade_class()?;
        class.students.get(self.grades.row)
    }

    pub fn grade_months_for<'a>(&self, class: &'a GradeClassData) -> &'a [GradeMonth] {
        grades::grade_months(class, self.grades_show_empty)
    }

    pub fn selected_grade_events(&self) -> Vec<GradeEvent> {
        let Some(class) = self.selected_grade_class() else {
            return Vec::new();
        };
        let Some(student) = class.students.get(self.grades.row) else {
            return Vec::new();
        };
        let months = self.grade_months_for(class);
        let Some(month) = months.get(self.grades.month) else {
            return Vec::new();
        };
        grades::grade_events(student, &month.key).to_vec()
    }

    pub fn selected_grade_event(&self) -> Option<GradeEvent> {
        self.selected_grade_events().get(self.grades.card).cloned()
    }

    pub fn grade_class_name(&self) -> String {
        self.selected_grade_class()
            .map(|class| class.name.clone())
            .unwrap_or_else(|| "—".to_string())
    }

    pub fn grade_month_name(&self) -> String {
        let Some(class) = self.selected_grade_class() else {
            return "—".to_string();
        };
        self.grade_months_for(class)
            .get(self.grades.month)
            .map(|month| month.label.clone())
            .unwrap_or_else(|| "—".to_string())
    }

    pub fn clamp_grade_cursors(&mut self) {
        let Some(data) = self.grade_data.clone() else {
            self.grades = GradeCursor::default();
            return;
        };
        if data.classes.is_empty() {
            self.grades = GradeCursor::default();
            return;
        }
        self.grades.class = self.grades.class.min(data.classes.len() - 1);
        let class = &data.classes[self.grades.class];
        if class.students.is_empty() {
            self.grades.row = 0;
        } else {
            self.grades.row = self.grades.row.min(class.students.len() - 1);
        }
        let months = grades::grade_months(class, self.grades_show_empty);
        if months.is_empty() {
            self.grades.month = 0;
        } else {
            self.grades.month = self.grades.month.min(months.len() - 1);
        }
        let events = class
            .students
            .get(self.grades.row)
            .zip(months.get(self.grades.month))
            .map(|(student, month)| grades::grade_events(student, &month.key))
            .unwrap_or(&[]);
        if events.is_empty() {
            self.grades.card = 0;
        } else {
            self.grades.card = self.grades.card.min(events.len() - 1);
        }
    }

    pub fn move_grade_class(&mut self, delta: isize) {
        self.grades.class = self.grades.class.saturating_add_signed(delta);
        self.grades.row = 0;
        self.grades.month = 0;
        self.grades.card = 0;
        self.clamp_grade_cursors();
    }

    pub fn move_grade_student(&mut self, delta: isize) {
        self.grades.row = self.grades.row.saturating_add_signed(delta);
        self.grades.card = 0;
        self.clamp_grade_cursors();
    }

    pub fn move_grade_month(&mut self, delta: isize) {
        self.grades.month = self.grades.month.saturating_add_signed(delta);
        self.grades.card = 0;
        self.clamp_grade_cursors();
    }

    fn grade_positions(&self) -> Vec<(usize, usize)> {
        let Some(class) = self.selected_grade_class() else {
            return Vec::new();
        };
        let Some(student) = class.students.get(self.grades.row) else {
            return Vec::new();
        };
        let mut positions = Vec::new();
        for (month_index, month) in self.grade_months_for(class).iter().enumerate() {
            for card_index in 0..grades::grade_events(student, &month.key).len() {
                positions.push((month_index, card_index));
            }
        }
        positions
    }

    pub fn move_grade_selection(&mut self, delta: isize) {
        let positions = self.grade_positions();
        if positions.is_empty() {
            self.grades.card = 0;
            return;
        }
        let current = positions
            .iter()
            .position(|&position| position == (self.grades.month, self.grades.card));
        let current = match current {
            Some(index) => index,
            None if delta >= 0 => positions
                .iter()
                .position(|(month, _)| *month >= self.grades.month)
                .map(|index| index.saturating_sub(1))
                .unwrap_or(positions.len().saturating_sub(1)),
            None => positions
                .iter()
                .rposition(|(month, _)| *month <= self.grades.month)
                .unwrap_or(0),
        };
        let next = current
            .saturating_add_signed(delta)
            .min(positions.len().saturating_sub(1));
        (self.grades.month, self.grades.card) = positions[next];
        self.clamp_grade_cursors();
    }

    pub fn move_grade_selection_edge(&mut self, last: bool) {
        let positions = self.grade_positions();
        if positions.is_empty() {
            self.grades.card = 0;
            return;
        }
        let position = if last { positions.len() - 1 } else { 0 };
        (self.grades.month, self.grades.card) = positions[position];
        self.clamp_grade_cursors();
    }

    pub fn cycle_grade_card(&mut self, delta: isize) {
        let events = self.selected_grade_events();
        if events.is_empty() {
            self.grades.card = 0;
            return;
        }
        let next = self.grades.card.saturating_add_signed(delta);
        self.grades.card = if next >= events.len() {
            0
        } else if delta < 0 && self.grades.card == 0 {
            events.len() - 1
        } else {
            next
        };
    }

    pub fn restore_grade_selection(&mut self, selection: Selection) {
        self.mode = Mode::Grades;
        let Some(data) = self.grade_data.clone() else {
            return;
        };
        if let Some(index) = data.class_index(&selection.cohort_class) {
            self.grades.class = index;
        }
        self.grades.row = 0;
        self.grades.month = 0;
        self.grades.card = 0;
        self.clamp_grade_cursors();

        let Some(class) = data.class(self.grades.class) else {
            return;
        };
        if let Some(index) = class
            .students
            .iter()
            .position(|student| student.slug == selection.student_slug)
        {
            self.grades.row = index;
        }
        self.clamp_grade_cursors();
        if selection.test_name.is_empty() {
            return;
        }
        let Some(student) = class.students.get(self.grades.row) else {
            return;
        };
        for (month_index, month) in grades::grade_months(class, self.grades_show_empty)
            .iter()
            .enumerate()
        {
            if let Some(card_index) =
                grades::grade_events(student, &month.key)
                    .iter()
                    .position(|event| {
                        event.test_name == selection.test_name
                            && event.cohort == selection.student_cohort
                    })
            {
                self.grades.month = month_index;
                self.grades.card = card_index;
                return;
            }
        }
    }

    pub fn grade_month_cohorts(
        &self,
        class: &GradeClassData,
        month: &str,
    ) -> Vec<GradeMonthCohort> {
        class.month_cohorts.get(month).cloned().unwrap_or_default()
    }
}

impl std::fmt::Debug for DidatticaApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DidatticaApp")
            .field("root", &self.root)
            .field("mode", &self.mode)
            .field("focus", &self.focus)
            .field("loaded", &self.loaded)
            .finish_non_exhaustive()
    }
}

/// Find the correction file of a grade event.
pub fn correction_files_for_event(state: &State, event: &GradeEvent) -> Option<(String, String)> {
    for cohort in &state.cohorts {
        if cohort.class != event.class || cohort.name != event.cohort {
            continue;
        }
        for student in &cohort.students {
            if student.slug != event.student_slug {
                continue;
            }
            if !student.has_correction {
                return None;
            }
            return Some((
                student.correction_path.clone()?,
                student.correction_source.clone()?,
            ));
        }
    }
    None
}
