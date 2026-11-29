//! Commands that touch the filesystem or external programs.

use super::{Focus, Mode, Picker, PickerItem, PickerKind, Selection, correction_files_for_event};
use crate::materiale::{Test, format_points, pointer_string};
use crate::sort::sort_options;
use gpui::Context;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreparedKind {
    Correction,
    Stats,
    Test,
}

impl super::DidatticaApp {
    // ------------------------------------------------------------------
    // Snapshot loading
    // ------------------------------------------------------------------

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load_serial += 1;
        let serial = self.load_serial;
        self.loading = true;
        self.set_status("loading…", false);
        let root = self.root.clone();
        let bun = self.cfg.bun.clone();
        let typst = self.cfg.typst.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { crate::materiale::load(&root, &bun, &typst) })
                .await;
            this.update(cx, |this, cx| {
                this.apply_load(serial, result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_load(&mut self, serial: u64, result: Result<crate::materiale::State, String>) {
        if serial != self.load_serial {
            return;
        }
        self.loading = false;
        match result {
            Ok(state) => {
                let previous = self.current_selection();
                let had_state = self.loaded;
                self.state = std::sync::Arc::new(state);
                self.loaded = true;
                self.load_err = None;
                self.grade_data = Some(std::sync::Arc::new(crate::grades::GradeData::build(
                    &self.state,
                )));
                self.clamp_cursors();
                self.clamp_grade_cursors();
                self.restore_selection(previous);
                self.clamp_cursors();
                self.clamp_grade_cursors();
                if !had_state {
                    self.focus = Focus::Left;
                }
                self.set_status(
                    format!(
                        "loaded {} cohorts · {} tests",
                        self.state.cohorts.len(),
                        self.state.tests.len()
                    ),
                    false,
                );
            }
            Err(error) => {
                self.load_err = Some(error.clone());
                self.set_status(format!("reload failed: {error}"), true);
                if !self.loaded {
                    self.overlay = Some(self.error_overlay("Snapshot error", &error, None));
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Typst preparation
    // ------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn prepare_document(
        &mut self,
        kind: PreparedKind,
        key: String,
        source: String,
        entry_name: &str,
        pdf_name: &str,
        edit_path: Option<String>,
        label: String,
        cx: &mut Context<Self>,
    ) {
        let runner = self.runner.clone();
        let entry_name = entry_name.to_string();
        let pdf_name = pdf_name.to_string();
        self.set_status(format!("compiling {label}…"), false);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runner.prepare(&key, &source, &entry_name, &pdf_name) })
                .await;
            this.update(cx, |this, cx| {
                this.finish_prepare(kind, label, edit_path, result, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn finish_prepare(
        &mut self,
        kind: PreparedKind,
        label: String,
        edit_path: Option<String>,
        result: Result<crate::runner::Prepared, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(_) => {
                self.set_status(format!("{label} · watching"), false);
                if kind == PreparedKind::Correction
                    && let Some(path) = edit_path.filter(|path| !path.is_empty())
                {
                    self.edit_path(&path, "correction", cx);
                }
            }
            Err(error) => {
                self.set_status(format!("{label}: failed"), true);
                self.overlay = Some(self.error_overlay("Typst error", &error, edit_path));
            }
        }
    }

    pub fn edit_path(&mut self, path: &str, label: &str, cx: &mut Context<Self>) {
        if path.is_empty() {
            self.set_status("empty path", true);
            return;
        }
        let path = path.to_string();
        let label = label.to_string();
        let runner = self.runner.clone();
        let refresh = self.cfg.refresh_after_editor;
        self.set_status(format!("editing {label}…"), false);
        cx.spawn(async move |this, cx| {
            let path_for_task = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { runner.open_editor_and_wait(Path::new(&path_for_task)) })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.set_status(format!("editor closed · {label}"), false);
                        if refresh {
                            this.reload(cx);
                        }
                    }
                    Err(error) => this.set_status(format!("editor: {error}"), true),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn prepare_correction(
        &mut self,
        key: String,
        source: String,
        path: String,
        display: String,
        cx: &mut Context<Self>,
    ) {
        let label = format!("correction · {display}");
        self.prepare_document(
            PreparedKind::Correction,
            key,
            source,
            "correzione.typ",
            "correzione.pdf",
            Some(path),
            label,
            cx,
        );
    }

    pub fn open_correction(&mut self, cx: &mut Context<Self>) {
        let (key, source, path, display) = match self.mode {
            Mode::Tests => {
                let Some(attempt) = self.selected_attempt() else {
                    self.set_status("no student selected", false);
                    return;
                };
                if !attempt.has_correction || attempt.correction_path.is_empty() {
                    self.set_status("this student has no correction", false);
                    return;
                }
                (
                    format!(
                        "tests/{}/{}/{}",
                        attempt.class, attempt.cohort, attempt.slug
                    ),
                    attempt.correction_source.clone(),
                    attempt.correction_path.clone(),
                    attempt.display_name.clone(),
                )
            }
            _ => {
                let Some(student) = self.selected_student() else {
                    self.set_status("no student selected", false);
                    return;
                };
                let (Some(source), Some(path)) = (
                    student.correction_source.clone(),
                    student.correction_path.clone(),
                ) else {
                    self.set_status("this student has no correction", false);
                    return;
                };
                (
                    format!(
                        "corrections/{}/{}/{}",
                        student.class, student.cohort, student.slug
                    ),
                    source,
                    path,
                    student.display_name.clone(),
                )
            }
        };
        self.prepare_correction(key, source, path, display, cx);
    }

    pub fn open_stats(&mut self, cx: &mut Context<Self>) {
        let Some(cohort) = self.selected_cohort() else {
            self.set_status("no cohort selected", false);
            return;
        };
        let key = format!("corrections/{}/{}/stats", cohort.class, cohort.name);
        let label = format!("stats · {}/{}", cohort.class, cohort.name);
        let source = cohort.stats_source.clone();
        let manifest = cohort.manifest_path.clone();
        self.prepare_document(
            PreparedKind::Stats,
            key,
            source,
            "stats.typ",
            "stats.pdf",
            Some(manifest),
            label,
            cx,
        );
    }

    pub fn compile_selected_test(&mut self, cx: &mut Context<Self>) {
        let Some(test) = self.selected_test() else {
            self.set_status("no test selected", false);
            return;
        };
        self.open_test_picker(test.clone(), String::new(), cx);
    }

    pub fn watch_current_test(&mut self, cx: &mut Context<Self>) {
        let Some(cohort) = self.selected_cohort() else {
            self.set_status("no cohort selected", false);
            return;
        };
        let mut name = pointer_string(&cohort.test_name);
        let mut preferred_set = String::new();
        if self.focus == Focus::Right
            && let Some(student) = self.selected_student()
        {
            if let Some(effective) = &student.effective_test {
                name = effective.clone();
            }
            preferred_set = pointer_string(&student.set);
        }
        if name.is_empty() {
            self.set_status("no test for this cohort", true);
            return;
        }
        let Some(test) = self.test_by_name(&name) else {
            self.set_status(format!("test not found: {name}"), true);
            return;
        };
        self.open_test_picker(test.clone(), preferred_set, cx);
    }

    pub fn watch_attempt_test(&mut self, cx: &mut Context<Self>) {
        let Some(test) = self.selected_test() else {
            self.set_status("no test selected", false);
            return;
        };
        let Some(attempt) = self.selected_attempt() else {
            self.set_status("no student selected", false);
            return;
        };
        self.open_test_picker(test.clone(), pointer_string(&attempt.set), cx);
    }

    fn open_test_picker(&mut self, test: Test, preferred_set: String, cx: &mut Context<Self>) {
        if test.sets.is_empty() {
            self.overlay = Some(self.error_overlay(
                "Cannot compile test",
                &format!("{} has no resolvable sets.", test.name),
                Some(test.descriptor_path.clone()),
            ));
            return;
        }
        if test.sets.len() == 1 {
            let set = test.sets[0].clone();
            self.prepare_test(test.name, test.descriptor_path, set.name, set.source, cx);
            return;
        }
        if !preferred_set.is_empty()
            && let Some(set) = test.sets.iter().find(|set| set.name == preferred_set)
        {
            self.prepare_test(
                test.name,
                test.descriptor_path,
                set.name.clone(),
                set.source.clone(),
                cx,
            );
            return;
        }

        let items = test
            .sets
            .iter()
            .map(|set| PickerItem {
                label: format!(
                    "{}  max {} · lode {}",
                    set.name,
                    format_points(Some(set.max_points)),
                    format_points(Some(set.laude_threshold))
                ),
                set: set.name.clone(),
                source: set.source.clone(),
                sort: None,
            })
            .collect();
        self.picker = Some(Picker {
            title: format!("Compile {} — choose a set", test.name),
            kind: PickerKind::CompileTest,
            items,
            cursor: 0,
            target: self.focus,
            test_name: test.name,
            scroll: gpui::ScrollHandle::new(),
        });
    }

    fn prepare_test(
        &mut self,
        test_name: String,
        descriptor_path: String,
        set_name: String,
        source: String,
        cx: &mut Context<Self>,
    ) {
        if source.is_empty() {
            self.overlay = Some(self.error_overlay(
                "Cannot compile test",
                &format!("No Typst source for set {set_name}."),
                Some(descriptor_path),
            ));
            return;
        }
        let key = format!("tests/{test_name}/{set_name}");
        let label = format!("test · {test_name} · {set_name}");
        self.prepare_document(
            PreparedKind::Test,
            key,
            source,
            &format!("{test_name}-{set_name}.typ"),
            &format!("{test_name}-{set_name}.pdf"),
            Some(descriptor_path),
            label,
            cx,
        );
    }

    // ------------------------------------------------------------------
    // Editing
    // ------------------------------------------------------------------

    pub fn edit_manifest(&mut self, cx: &mut Context<Self>) {
        let Some(cohort) = self.selected_cohort() else {
            self.set_status("no cohort selected", false);
            return;
        };
        let path = cohort.manifest_path.clone();
        self.edit_path(&path, "manifest", cx);
    }

    pub fn edit_correction(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Tests => {
                let Some(attempt) = self.selected_attempt() else {
                    self.set_status("no correction selected", false);
                    return;
                };
                if !attempt.has_correction || attempt.correction_path.is_empty() {
                    self.set_status("no correction selected", false);
                    return;
                }
                let path = attempt.correction_path.clone();
                self.edit_path(&path, "correction", cx);
            }
            _ => {
                let Some(student) = self.selected_student() else {
                    self.set_status("no correction selected", false);
                    return;
                };
                let Some(path) = student.correction_path.clone() else {
                    self.set_status("no correction selected", false);
                    return;
                };
                self.edit_path(&path, "correction", cx);
            }
        }
    }

    pub fn edit_test_descriptor(&mut self, cx: &mut Context<Self>) {
        let Some(test) = self.selected_test() else {
            self.set_status("no test selected", false);
            return;
        };
        let path = test.descriptor_path.clone();
        self.edit_path(&path, "test descriptor", cx);
    }

    pub fn edit_grade_correction(&mut self, cx: &mut Context<Self>) {
        let Some(event) = self.selected_grade_event() else {
            self.set_status("no grade selected", false);
            return;
        };
        let Some((path, _)) = correction_files_for_event(&self.state, &event) else {
            self.set_status("this student has no correction", false);
            return;
        };
        self.edit_path(&path, "correction", cx);
    }

    // ------------------------------------------------------------------
    // Cross-view navigation
    // ------------------------------------------------------------------

    pub fn go_to_test(&mut self) {
        if self.mode == Mode::Tests {
            self.set_status("already in tests", false);
            return;
        }
        self.goto_test_from_correction(self.focus == Focus::Right);
    }

    fn goto_test_from_correction(&mut self, use_effective: bool) {
        let Some(cohort) = self.selected_cohort() else {
            self.set_status("no cohort selected", false);
            return;
        };
        let mut name = pointer_string(&cohort.test_name);
        if use_effective
            && let Some(student) = self.selected_student()
            && let Some(effective) = &student.effective_test
        {
            name = effective.clone();
        }
        if name.is_empty() {
            self.set_status("no test for this cohort", true);
            return;
        }
        let Some(index) = self.test_index(&name) else {
            self.set_status(format!("test not found: {name}"), true);
            return;
        };
        let student = self.selected_student().cloned();
        self.push_history();
        self.mode = Mode::Tests;
        self.focus = Focus::Left;
        self.left_cursor = index;
        self.right_cursor = 0;
        self.clamp_cursors();
        if use_effective
            && let Some(student) = student
            && let Some(attempt) = self.attempt_index(&student.slug, &student.cohort)
        {
            self.focus = Focus::Right;
            self.right_cursor = attempt;
        }
        self.set_status(format!("tests · {name}"), false);
    }

    pub fn goto_grade_test(&mut self) {
        let Some(event) = self.selected_grade_event() else {
            self.set_status("no grade selected", false);
            return;
        };
        let Some(index) = self.test_index(&event.test_name) else {
            self.set_status(format!("test not found: {}", event.test_name), true);
            return;
        };
        self.push_history();
        self.mode = Mode::Tests;
        self.focus = Focus::Left;
        self.left_cursor = index;
        self.right_cursor = 0;
        self.clamp_cursors();
        if let Some(attempt) = self.attempt_index(&event.student_slug, &event.cohort) {
            self.focus = Focus::Right;
            self.right_cursor = attempt;
        }
        self.set_status(format!("tests · {}", event.test_name), false);
    }

    pub fn open_grade_correction(&mut self) {
        let Some(event) = self.selected_grade_event() else {
            self.set_status("no grade selected", false);
            return;
        };
        self.push_history();
        let selection = Selection {
            mode: Mode::Corrections,
            cohort_class: event.class.clone(),
            cohort_name: event.cohort.clone(),
            student_slug: event.student_slug.clone(),
            student_cohort: event.cohort.clone(),
            ..Selection::default()
        };
        self.restore_selection(selection);
        self.focus = Focus::Right;
        self.clamp_cursors();
        self.set_status(
            format!(
                "correction · {}/{} · {}",
                event.class, event.cohort, event.student_name
            ),
            false,
        );
    }

    pub fn open_grade_correction_file(&mut self, cx: &mut Context<Self>) {
        let Some(event) = self.selected_grade_event() else {
            self.set_status("no grade selected", false);
            return;
        };
        let Some((path, source)) = correction_files_for_event(&self.state, &event) else {
            self.set_status("this student has no correction", false);
            return;
        };
        let key = format!(
            "corrections/{}/{}/{}",
            event.class, event.cohort, event.student_slug
        );
        self.prepare_correction(key, source, path, event.student_name.clone(), cx);
    }

    // ------------------------------------------------------------------
    // Shell / explorer
    // ------------------------------------------------------------------

    pub fn go_shell(&mut self, cx: &mut Context<Self>) {
        let Some((directory, label)) = self.current_directory() else {
            self.set_status("no directory selected", true);
            return;
        };
        let runner = self.runner.clone();
        let dir = directory.clone();
        self.set_status(format!("opening shell · {label}"), false);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runner.open_shell(&dir) })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => this.set_status(format!("shell started · {label}"), false),
                    Err(error) => this.set_status(format!("shell: {error}"), true),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn go_explorer(&mut self, cx: &mut Context<Self>) {
        let Some((directory, label)) = self.current_directory() else {
            self.set_status("no directory selected", true);
            return;
        };
        let runner = self.runner.clone();
        let dir = directory.clone();
        self.set_status(format!("opening explorer · {label}"), false);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runner.open_explorer(&dir) })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => this.set_status(format!("explorer started · {label}"), false),
                    Err(error) => this.set_status(format!("explorer: {error}"), true),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------
    // Sort picker
    // ------------------------------------------------------------------

    pub fn open_sort_menu(&mut self) {
        let options = sort_options(self.mode, self.focus);
        if options.is_empty() {
            self.set_status("nothing to sort", false);
            return;
        }
        let current = self.sort_for(self.focus);
        let mut cursor = 0;
        let items = options
            .iter()
            .enumerate()
            .map(|(index, option)| {
                if option.mode == current {
                    cursor = index;
                }
                PickerItem {
                    label: format!("{}  {}  {}", index + 1, option.key, option.label),
                    set: String::new(),
                    source: String::new(),
                    sort: Some(option.mode),
                }
            })
            .collect();
        self.picker = Some(Picker {
            title: format!("Sort {}", self.context_name()),
            kind: PickerKind::Sort,
            items,
            cursor,
            target: self.focus,
            test_name: String::new(),
            scroll: gpui::ScrollHandle::new(),
        });
    }

    pub fn confirm_picker(&mut self, cx: &mut Context<Self>) {
        let Some(mut picker) = self.picker.clone() else {
            return;
        };
        if picker.items.is_empty() {
            self.picker = None;
            return;
        }
        picker.cursor = picker.cursor.min(picker.items.len() - 1);
        let item = picker.items[picker.cursor].clone();
        self.picker = None;
        match picker.kind {
            PickerKind::Sort => {
                if let Some(mode) = item.sort {
                    self.apply_sort(picker.target, mode);
                }
            }
            PickerKind::CompileTest => {
                let Some(test) = self.test_by_name(&picker.test_name).cloned() else {
                    self.set_status("no test selected", true);
                    return;
                };
                self.prepare_test(test.name, test.descriptor_path, item.set, item.source, cx);
            }
        }
    }

    pub fn sort_picker_index(&self, key: &str) -> Option<usize> {
        let picker = self.picker.as_ref()?;
        if let Ok(number) = key.parse::<usize>()
            && (1..=picker.items.len()).contains(&number)
        {
            return Some(number - 1);
        }
        picker
            .items
            .iter()
            .position(|item| item.sort.is_some_and(|mode| mode.key() == key))
    }

    pub fn error_overlay(
        &self,
        title: &str,
        text: &str,
        edit_path: Option<String>,
    ) -> super::Overlay {
        super::Overlay {
            title: title.to_string(),
            lines: text
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|line| wrap_text(&line, 96))
                .collect(),
            edit_path,
            is_error: true,
            offset: 0,
            scroll: gpui::ScrollHandle::new(),
        }
    }
}

fn wrap_text(value: &str, width: usize) -> Vec<String> {
    if value.chars().count() <= width {
        return vec![value.to_string()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in value.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
