//! Keyboard and mouse handling.

use super::{Focus, Mode};
use gpui::{KeyDownEvent, Modifiers, ScrollDelta, ScrollWheelEvent, Window};
use std::time::{Duration, Instant};

const WHEEL_COALESCE: Duration = Duration::from_millis(45);

#[derive(Debug, Clone)]
struct Keys {
    key: String,
    text: String,
    modifiers: Modifiers,
}

impl Keys {
    fn new(event: &KeyDownEvent) -> Self {
        let keystroke = &event.keystroke;
        Self {
            key: keystroke.key.clone(),
            text: keystroke
                .key_char
                .clone()
                .unwrap_or_else(|| keystroke.key.clone()),
            modifiers: keystroke.modifiers,
        }
    }

    fn plain(&self, value: &str) -> bool {
        !self.modifiers.control
            && !self.modifiers.alt
            && !self.modifiers.platform
            && (self.key == value || self.text == value)
    }

    fn ctrl(&self, value: &str) -> bool {
        self.modifiers.control
            && !self.modifiers.alt
            && !self.modifiers.platform
            && self.key.eq_ignore_ascii_case(value)
    }

    fn is_ctrl_c(&self) -> bool {
        self.ctrl("c")
    }
}

impl super::DidatticaApp {
    pub fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let keys = Keys::new(event);
        if keys.is_ctrl_c() {
            cx.quit();
            return;
        }
        if self.overlay.is_some() {
            self.handle_overlay_key(&keys);
            self.open_pending_edit(cx);
            cx.notify();
            return;
        }
        if self.picker.is_some() {
            self.handle_picker_key(&keys, cx);
            cx.notify();
            return;
        }
        if self.finder.is_some() {
            self.handle_finder_key(&keys, event, cx);
            cx.notify();
            return;
        }

        if self.pending_g {
            self.pending_g = false;
            if keys.plain("escape") {
                self.clear_status();
                cx.notify();
                return;
            }
            if keys.plain("s") {
                self.go_shell(cx);
                cx.notify();
                return;
            }
            if keys.plain("x") {
                self.go_explorer(cx);
                cx.notify();
                return;
            }
            if keys.plain("t") {
                self.go_to_test();
                cx.notify();
                return;
            }
            if keys.plain("g") {
                self.left_cursor = 0;
                self.right_cursor = 0;
                self.set_status("top", false);
                cx.notify();
                return;
            }
        }

        if keys.plain("q") || keys.ctrl("q") {
            cx.quit();
            return;
        }
        if keys.plain("?") || keys.plain("f1") {
            self.overlay = Some(self.help_overlay());
            cx.notify();
            return;
        }
        if keys.plain("/") || keys.ctrl("f") || keys.ctrl("k") {
            self.open_finder();
            cx.notify();
            return;
        }
        if keys.plain(",") {
            if self.mode == Mode::Grades {
                self.set_status("grades has no sort menu", false);
            } else {
                self.open_sort_menu();
            }
            cx.notify();
            return;
        }
        if keys.ctrl("o") || keys.ctrl("p") {
            let moved = self.go_back();
            self.set_status(
                if moved {
                    "back"
                } else {
                    "no previous location"
                },
                false,
            );
            cx.notify();
            return;
        }
        if keys.ctrl("i") || keys.ctrl("n") {
            let moved = self.go_forward();
            self.set_status(if moved { "forward" } else { "no next location" }, false);
            cx.notify();
            return;
        }
        if keys.plain("tab") {
            if self.mode == Mode::Grades {
                self.handle_grades_key(&keys, cx);
            } else {
                self.switch_focus();
            }
            cx.notify();
            return;
        }
        if keys.key == "tab" && keys.modifiers.shift {
            if self.mode == Mode::Grades {
                self.handle_grades_key(&keys, cx);
            } else {
                self.switch_focus();
            }
            cx.notify();
            return;
        }
        if keys.plain("1") {
            self.set_mode(Mode::Corrections);
            cx.notify();
            return;
        }
        if keys.plain("2") {
            self.set_mode(Mode::Tests);
            cx.notify();
            return;
        }
        if keys.plain("3") {
            self.set_mode(Mode::Grades);
            cx.notify();
            return;
        }
        if keys.plain("r") || keys.ctrl("r") {
            self.reload(cx);
            cx.notify();
            return;
        }
        if keys.plain("g") {
            if self.mode == Mode::Grades {
                self.set_status("g prefix is not available in grades", false);
            } else {
                self.pending_g = true;
                self.set_status(
                    "g…  s shell · x files · t tests · g top · esc cancel",
                    false,
                );
            }
            cx.notify();
            return;
        }
        if keys.plain("escape") {
            self.pending_g = false;
            self.clear_status();
            cx.notify();
            return;
        }

        if self.mode == Mode::Grades {
            self.handle_grades_key(&keys, cx);
            cx.notify();
            return;
        }

        if keys.plain("left") || keys.plain("right") {
            self.switch_focus();
            cx.notify();
            return;
        }

        if keys.plain("up") || keys.plain("k") {
            self.move_up();
        } else if keys.plain("down") || keys.plain("j") {
            self.move_down();
        } else if keys.plain("pageup") || keys.ctrl("u") {
            self.page_up();
        } else if keys.plain("pagedown") || keys.ctrl("d") {
            self.page_down();
        } else if keys.plain("home") {
            self.home();
        } else if keys.plain("end") || keys.plain("G") {
            self.end();
        } else if keys.plain("enter") {
            self.enter(cx);
        } else {
            match self.mode {
                Mode::Corrections => self.handle_corrections_key(&keys, cx),
                Mode::Tests => self.handle_tests_key(&keys, cx),
                Mode::Grades => {}
            }
        }
        cx.notify();
    }

    fn handle_overlay_key(&mut self, keys: &Keys) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        if keys.plain("escape") || keys.plain("q") || keys.plain("?") {
            self.overlay = None;
            return;
        }
        if keys.plain("e") {
            if let Some(path) = overlay.edit_path.clone() {
                self.overlay = None;
                // The caller owns the context; stash the path in the status so
                // the editor can be opened by the key handler's caller.
                self.set_status(format!("edit · {path}"), false);
                self.pending_edit = Some(path);
            }
            return;
        }
        let overlay = self.overlay.as_mut().unwrap();
        match keys.key.as_str() {
            "up" | "k" => overlay.offset = overlay.offset.saturating_sub(1),
            "down" | "j" => overlay.offset += 1,
            "pageup" => overlay.offset = overlay.offset.saturating_sub(8),
            "pagedown" => overlay.offset += 8,
            "home" => overlay.offset = 0,
            "end" => overlay.offset = overlay.lines.len().saturating_sub(1),
            _ => {}
        }
        overlay.offset = overlay.offset.min(overlay.lines.len().saturating_sub(1));
        overlay.scroll.scroll_to_item(overlay.offset);
    }

    fn handle_picker_key(&mut self, keys: &Keys, cx: &mut gpui::Context<Self>) {
        let Some(is_sort) = self
            .picker
            .as_ref()
            .map(|picker| picker.kind == super::PickerKind::Sort)
        else {
            return;
        };
        if keys.plain("escape") || keys.plain("q") {
            self.picker = None;
            return;
        }
        if keys.plain("up") || keys.plain("k") {
            if let Some(picker) = self.picker.as_mut() {
                picker.cursor = picker.cursor.saturating_sub(1);
            }
            return;
        }
        if keys.plain("down") || keys.plain("j") {
            if let Some(picker) = self.picker.as_mut() {
                picker.cursor = (picker.cursor + 1).min(picker.items.len().saturating_sub(1));
            }
            return;
        }
        if keys.plain("enter") {
            self.confirm_picker(cx);
            return;
        }
        if is_sort {
            let key = if keys.text.chars().count() == 1 {
                keys.text.clone()
            } else {
                keys.key.clone()
            };
            if let Some(index) = self.sort_picker_index(&key) {
                if let Some(picker) = self.picker.as_mut() {
                    picker.cursor = index;
                }
                self.confirm_picker(cx);
            }
        }
    }

    fn handle_finder_key(
        &mut self,
        keys: &Keys,
        event: &KeyDownEvent,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(finder) = self.finder.as_mut() else {
            return;
        };
        if keys.plain("escape") {
            self.finder = None;
            self.clear_status();
            return;
        }
        if keys.plain("enter") {
            self.confirm_finder();
            return;
        }
        if keys.plain("up") || keys.ctrl("p") {
            finder.cursor = finder.cursor.saturating_sub(1);
            finder.scroll.scroll_to_item(finder.cursor);
            return;
        }
        if keys.plain("down") || keys.ctrl("n") {
            finder.cursor = (finder.cursor + 1).min(finder.matches.len().saturating_sub(1));
            finder.scroll.scroll_to_item(finder.cursor);
            return;
        }
        if keys.plain("backspace") || keys.ctrl("h") {
            finder.query.pop();
            self.refresh_finder(false);
            return;
        }
        if keys.ctrl("u") {
            finder.query.clear();
            self.refresh_finder(false);
            return;
        }
        if keys.ctrl("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                finder
                    .query
                    .push_str(&text.replace(['\n', '\r', '\t'], " "));
                self.refresh_finder(false);
            }
            return;
        }
        if keys.ctrl("w") {
            while finder.query.ends_with(' ') {
                finder.query.pop();
            }
            while !finder.query.ends_with(' ') && finder.query.pop().is_some() {}
            self.refresh_finder(false);
            return;
        }

        let text = event
            .keystroke
            .key_char
            .clone()
            .or_else(|| (keys.key == "space").then(|| " ".to_string()));
        if let Some(text) = text
            && !keys.modifiers.control
            && !keys.modifiers.alt
            && !keys.modifiers.platform
            && text.chars().all(|character| !character.is_control())
        {
            finder.query.push_str(&text);
            self.refresh_finder(false);
        }
    }

    fn handle_corrections_key(&mut self, keys: &Keys, cx: &mut gpui::Context<Self>) {
        if keys.plain("s") {
            self.open_stats(cx);
        } else if keys.plain("t") {
            self.watch_current_test(cx);
        } else if keys.plain("e") {
            if self.focus == Focus::Left {
                self.edit_manifest(cx);
            } else {
                self.edit_correction(cx);
            }
        }
    }

    fn handle_tests_key(&mut self, keys: &Keys, cx: &mut gpui::Context<Self>) {
        if keys.plain("c") {
            self.compile_selected_test(cx);
        } else if keys.plain("t") {
            if self.focus == Focus::Right {
                self.watch_attempt_test(cx);
            }
        } else if keys.plain("e") {
            if self.focus == Focus::Left {
                self.edit_test_descriptor(cx);
            } else {
                self.edit_correction(cx);
            }
        }
    }

    fn handle_grades_key(&mut self, keys: &Keys, cx: &mut gpui::Context<Self>) {
        if keys.ctrl("u") {
            self.move_grade_student(-6);
            return;
        }
        if keys.ctrl("d") {
            self.move_grade_student(6);
            return;
        }
        // Printable keys use `key_char` so shift+K, shift+H, shift+L, shift+J
        // remain distinguishable from their lowercase counterparts.
        let pressed = if keys.key.chars().count() == 1 {
            keys.text.as_str()
        } else {
            keys.key.as_str()
        };
        match pressed {
            "[" => {
                self.move_grade_class(-1);
                let name = self.grade_class_name();
                self.set_status(format!("class · {name}"), false);
            }
            "]" => {
                self.move_grade_class(1);
                let name = self.grade_class_name();
                self.set_status(format!("class · {name}"), false);
            }
            "H" => {
                self.move_grade_month(-1);
                let name = self.grade_month_name();
                self.set_status(format!("month · {name}"), false);
            }
            "L" => {
                self.move_grade_month(1);
                let name = self.grade_month_name();
                self.set_status(format!("month · {name}"), false);
            }
            "left" | "h" => self.move_grade_selection(-1),
            "right" | "l" => self.move_grade_selection(1),
            "0" => self.move_grade_selection_edge(false),
            "$" => self.move_grade_selection_edge(true),
            "up" | "k" => self.move_grade_student(-1),
            "down" | "j" => self.move_grade_student(1),
            "K" => self.move_grade_student(-5),
            "J" => self.move_grade_student(5),
            "pageup" => self.move_grade_student(-6),
            "pagedown" => self.move_grade_student(6),
            "home" => {
                self.grades.row = 0;
                self.grades.month = 0;
                self.grades.card = 0;
                self.clamp_grade_cursors();
            }
            "end" => {
                let last = self.selected_grade_class().map(|class| {
                    (
                        class.students.len().saturating_sub(1),
                        self.grade_months_for(class).len().saturating_sub(1),
                    )
                });
                if let Some((row, month)) = last {
                    self.grades.row = row;
                    self.grades.month = month;
                    self.grades.card = 0;
                    self.clamp_grade_cursors();
                }
            }
            "tab" => {
                let delta = if keys.modifiers.shift { -1 } else { 1 };
                self.cycle_grade_card(delta);
            }
            "enter" => self.open_grade_correction_file(cx),
            "e" => self.edit_grade_correction(cx),
            "t" => self.goto_grade_test(),
            "c" => self.open_grade_correction(),
            "s" => {
                self.grades_panel_open = !self.grades_panel_open;
                self.set_status(
                    if self.grades_panel_open {
                        "legend + stats panel opened"
                    } else {
                        "legend + stats panel closed"
                    },
                    false,
                );
            }
            "x" => {
                self.grades_show_empty = !self.grades_show_empty;
                self.clamp_grade_cursors();
                self.set_status(
                    if self.grades_show_empty {
                        "months · all"
                    } else {
                        "months · with grades"
                    },
                    false,
                );
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Mouse
    // ------------------------------------------------------------------

    fn accept_wheel(&mut self, direction: i32) -> bool {
        let now = Instant::now();
        if self.last_wheel_dir == direction
            && self
                .last_wheel_at
                .is_some_and(|last| now.duration_since(last) < WHEEL_COALESCE)
        {
            return false;
        }
        self.last_wheel_at = Some(now);
        self.last_wheel_dir = direction;
        true
    }

    pub fn wheel_lists(&mut self, focus: Focus, event: &ScrollWheelEvent) {
        let (x, y) = scroll_delta(event);
        let direction = if y.abs() >= x.abs() {
            y.signum()
        } else {
            x.signum()
        };
        if direction == 0.0 || !self.accept_wheel(direction as i32) {
            return;
        }
        self.focus = focus;
        match focus {
            Focus::Left => self.move_left(direction as isize),
            Focus::Right => self.move_right(direction as isize),
        }
    }

    pub fn wheel_grades(&mut self, event: &ScrollWheelEvent) {
        let (x, y) = scroll_delta(event);
        let horizontal = event.modifiers.shift || x.abs() > y.abs();
        let direction = if horizontal { x.signum() } else { y.signum() };
        if direction == 0.0 || !self.accept_wheel(direction as i32) {
            return;
        }
        if horizontal {
            self.move_grade_month(direction as isize);
        } else {
            self.move_grade_student(direction as isize);
        }
    }

    pub fn click_left_row(
        &mut self,
        position: usize,
        click_count: usize,
        cx: &mut gpui::Context<Self>,
    ) {
        if position >= self.left_count() {
            return;
        }
        let same = self.focus == Focus::Left && self.left_cursor == position;
        if click_count >= 2 || same {
            self.focus = Focus::Left;
            self.left_cursor = position;
            self.right_cursor = 0;
            self.clamp_cursors();
            if self.right_count() > 0 {
                self.push_history();
                self.focus = Focus::Right;
            }
            cx.notify();
            return;
        }
        self.focus = Focus::Left;
        self.left_cursor = position;
        self.right_cursor = 0;
        self.clamp_cursors();
        cx.notify();
    }

    pub fn click_right_row(
        &mut self,
        position: usize,
        click_count: usize,
        cx: &mut gpui::Context<Self>,
    ) {
        if position >= self.right_count() {
            return;
        }
        let same = self.focus == Focus::Right && self.right_cursor == position;
        self.focus = Focus::Right;
        self.right_cursor = position;
        self.clamp_cursors();
        if click_count >= 2 || same {
            self.open_correction(cx);
        }
        cx.notify();
    }

    pub fn click_grade_class(&mut self, index: usize) {
        if index
            >= self
                .grade_data()
                .map(|data| data.classes.len())
                .unwrap_or(0)
        {
            return;
        }
        if index != self.grades.class {
            self.grades.class = index;
            self.grades.row = 0;
            self.grades.month = 0;
            self.grades.card = 0;
            self.clamp_grade_cursors();
            self.set_status(format!("class · {}", self.grade_class_name()), false);
        }
    }

    pub fn click_grade_month(&mut self, month: usize) {
        if self
            .selected_grade_class()
            .and_then(|class| self.grade_months_for(class).get(month))
            .is_some()
        {
            self.grades.month = month;
            self.grades.card = 0;
            self.clamp_grade_cursors();
        }
    }

    pub fn click_grade_cell(
        &mut self,
        row: usize,
        month: usize,
        card: Option<usize>,
        click_count: usize,
        cx: &mut gpui::Context<Self>,
    ) {
        let same = self.grades.row == row
            && self.grades.month == month
            && card.is_some_and(|card| card == self.grades.card);
        self.grades.row = row;
        self.grades.month = month;
        if let Some(card) = card {
            self.grades.card = card;
        } else {
            self.grades.card = 0;
        }
        self.clamp_grade_cursors();
        if click_count >= 2 || (same && card.is_some()) {
            self.open_grade_correction_file(cx);
        }
        cx.notify();
    }

    pub fn click_mode(&mut self, mode: Mode) {
        self.set_mode(mode);
    }

    pub fn open_pending_edit(&mut self, cx: &mut gpui::Context<Self>) {
        if let Some(path) = self.pending_edit.take() {
            self.edit_path(&path, "edit", cx);
        }
    }
}

fn scroll_delta(event: &ScrollWheelEvent) -> (f32, f32) {
    match event.delta {
        ScrollDelta::Lines(point) => (point.x, point.y),
        ScrollDelta::Pixels(point) => (f32::from(point.x), f32::from(point.y)),
    }
}
