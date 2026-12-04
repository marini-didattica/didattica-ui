//! GPUI rendering.

use super::{DidatticaApp, Focus, Mode, PickerKind};
use crate::grades::{
    self, GradeClassData, GradeEvent, GradeMonth, format_grade_value, format_stat,
};
use crate::materiale::{
    Attempt, Cohort, Student, Test, format_grade, format_points, pointer_string, value_string,
};
use crate::theme::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, MouseButton, ScrollWheelEvent, SharedString, Window, div,
    prelude::*, px, rgb, rgba,
};
use std::path::Path;

const HEADER_H: f32 = 72.0;
const FOOTER_H: f32 = 54.0;
const PANE_TITLE_H: f32 = 36.0;
const GRADE_ROW_H: f32 = 36.0;
const GRADE_CARD_W: f32 = 30.0;
const GRADE_CARD_H: f32 = 24.0;
const GRADE_CARD_GAP: f32 = 4.0;
const GRADE_COHORT_GAP: f32 = 6.0;
const GRADE_MONTH_GAP: f32 = 10.0;
const GRADE_NAME_W: f32 = 190.0;

impl gpui::Render for DidatticaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let width = f32::from(size.width);
        let height = f32::from(size.height);

        let mut root = div()
            .id("didattica-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(px(self.cfg.font_size))
            .line_height(px((self.cfg.font_size * 1.35).max(16.0)))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event, window, cx| {
                this.handle_key(event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window);
                    cx.notify();
                }),
            )
            .child(self.render_header(cx))
            .child(self.render_body(width, height, cx))
            .child(self.render_footer(cx));

        if self.overlay.is_some() || self.picker.is_some() || self.finder.is_some() {
            root = root.child(self.render_modal(width, height, cx));
        }

        root
    }
}

impl DidatticaApp {
    fn render_header(&mut self, cx: &mut Context<Self>) -> Div {
        let root_name = self
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("materiale");
        let snapshot = if self.loading {
            "loading…".to_string()
        } else if self.loaded {
            format!(
                "{} cohorts · {} tests",
                self.state.cohorts.len(),
                self.state.tests.len()
            )
        } else {
            "no snapshot".to_string()
        };

        let title = div()
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(ACCENT))
                    .child("didattica-ui"),
            )
            .child(
                div()
                    .text_color(rgb(DIM))
                    .text_size(px(12.))
                    .child(format!("· {root_name}")),
            )
            .when(!self.state.issues.is_empty(), |this| {
                this.child(chip(
                    format!("⚠ {} issues", self.state.issues.len()),
                    YELLOW,
                    CHIP_TEXT,
                ))
            });

        let mut tabs = div().flex().items_center().gap(px(6.));
        for mode in [Mode::Corrections, Mode::Tests, Mode::Grades] {
            let active = self.mode == mode;
            let label = format!("{} {}", mode.digit(), mode.title());
            tabs = tabs.child(self.render_mode_tab(mode, label, active, cx));
        }

        let right = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .child(snapshot),
            )
            .child(self.header_button("reload", "r", cx, |this, cx| this.reload(cx)))
            .child(self.header_button("help", "?", cx, |this, cx| {
                this.overlay = Some(this.help_overlay());
                cx.notify();
            }));

        let line1 = div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .child(title)
            .child(right);

        let focus_label = match self.mode {
            Mode::Grades => format!("class: {}", self.grade_class_name()),
            _ => format!("focus: {}", self.focus.title()),
        };
        let line2 = div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .child(tabs)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(dim_chip(focus_label))
                    .when(self.mode != Mode::Grades, |this| {
                        this.child(dim_chip(format!(
                            "sort: {}",
                            self.sort_for(self.focus).label()
                        )))
                    })
                    .child(dim_chip(if self.loading {
                        "refreshing".to_string()
                    } else {
                        format!("font {:.0}px", self.cfg.font_size)
                    })),
            );

        div()
            .h(px(HEADER_H))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(6.))
            .px(px(16.))
            .bg(rgb(TITLE_BG))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(line1)
            .child(line2)
    }

    fn render_mode_tab(
        &self,
        mode: Mode,
        label: String,
        active: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut tab = div()
            .id(("mode-tab", mode.digit().as_bytes()[0] as usize))
            .flex()
            .items_center()
            .h(px(26.))
            .px(px(10.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(12.))
            .child(label);
        if active {
            tab = tab
                .bg(rgb(ACCENT))
                .text_color(rgb(CHIP_TEXT))
                .font_weight(gpui::FontWeight::SEMIBOLD);
        } else {
            tab = tab
                .bg(rgb(PANEL_ALT))
                .text_color(rgb(DIM))
                .hover(|style| style.bg(rgb(HOVER_BG)).text_color(rgb(TEXT)));
        }
        tab.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.click_mode(mode);
            cx.notify();
        }))
    }

    fn header_button(
        &self,
        label: &'static str,
        key: &'static str,
        cx: &mut Context<Self>,
        action: fn(&mut Self, &mut Context<Self>),
    ) -> impl IntoElement {
        div()
            .id(("header-button", label.as_bytes()[0] as usize))
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(24.))
            .px(px(8.))
            .rounded(px(6.))
            .bg(rgb(PANEL_ALT))
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER_BG)).text_color(rgb(TEXT)))
            .child(label)
            .child(keycap(key))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                action(this, cx);
                cx.notify();
            }))
    }

    fn render_footer(&mut self, _cx: &mut Context<Self>) -> Div {
        let status_color = if self.status_err {
            rgb(RED)
        } else if self.loading {
            rgb(YELLOW)
        } else if self.loaded {
            rgb(GREEN)
        } else {
            rgb(DIM)
        };
        let status = if self.status.is_empty() {
            if self.loaded {
                "ready".to_string()
            } else {
                "loading…".to_string()
            }
        } else {
            self.status.clone()
        };

        let hints = self.hint_line();
        div()
            .h(px(FOOTER_H))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(3.))
            .px(px(16.))
            .bg(rgb(TITLE_BG))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(status_color)
                            .child(if self.loading { "◌ " } else { "" })
                            .child(status),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(11.))
                            .text_color(rgb(DIM))
                            .child(keycap("r"))
                            .child("reload")
                            .child(keycap("?"))
                            .child("help")
                            .child(keycap("q"))
                            .child("quit"),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(DIM))
                    .truncate()
                    .child(hints),
            )
    }

    fn hint_line(&self) -> String {
        if self.pending_g {
            return "g…  s shell · x files · t tests · g top · esc cancel".to_string();
        }
        match self.mode {
            Mode::Grades => {
                "[ ] class · H/L month · h/l grade · 0/$ first/last · j/k student · K/J 5 · tab card · enter correction · e json · t test · c corr · s panel · x months".to_string()
            }
            Mode::Tests => {
                if self.focus == Focus::Left {
                    "↑↓ j/k · tab focus · / find · , sort · c compile · e test json · gs shell · gx files · ? help".to_string()
                } else {
                    "↑↓ j/k · tab focus · / find · , sort · enter open correction · t watch set · e json · gs shell · gx files".to_string()
                }
            }
            Mode::Corrections => {
                if self.focus == Focus::Left {
                    "↑↓ j/k · tab focus · / find · , sort · s stats · t watch · gt tests · e manifest · gs shell · gx files".to_string()
                } else {
                    "↑↓ j/k · tab focus · / find · , sort · enter open · s stats · t watch · gt tests · e json · gs shell · gx files".to_string()
                }
            }
        }
    }

    fn render_body(&mut self, width: f32, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let body_height = (height - HEADER_H - FOOTER_H).max(120.0);
        if !self.loaded {
            let message = self
                .load_err
                .as_ref()
                .map(|error| format!("cannot load state\n\n{error}"))
                .unwrap_or_else(|| "loading state…".to_string());
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(16.))
                        .text_color(if self.load_err.is_some() {
                            rgb(RED)
                        } else {
                            rgb(DIM)
                        })
                        .child(message),
                )
                .into_any_element();
        }

        if self.mode == Mode::Grades {
            return self.render_grades_body(width, body_height, cx);
        }
        self.render_lists_body(width, body_height, cx)
    }

    // ------------------------------------------------------------------
    // Corrections / tests
    // ------------------------------------------------------------------

    fn render_lists_body(
        &mut self,
        width: f32,
        _height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let left_width = (width * 0.36).clamp(300.0, 470.0);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
            .child(self.render_left_pane(left_width, cx))
            .child(self.render_right_pane(cx))
            .into_any_element()
    }

    fn pane_shell(&self, focused: bool) -> Div {
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(8.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(if focused {
                rgb(BORDER_FOCUS)
            } else {
                rgb(BORDER)
            })
    }

    fn pane_title(&self, title: String, count: usize, focused: bool) -> Div {
        div()
            .h(px(PANE_TITLE_H))
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.))
            .bg(rgb(TITLE_BG))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if focused { rgb(ACCENT) } else { rgb(TEXT) })
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(DIM))
                            .child(format!("({count})")),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(FAINT))
                    .child(if focused { "FOCUSED" } else { "" }),
            )
    }

    fn render_left_pane(&mut self, width: f32, cx: &mut Context<Self>) -> Div {
        let title = match self.mode {
            Mode::Tests => "Tests".to_string(),
            _ => "Corrections".to_string(),
        };
        let count = self.left_count();
        let focused = self.focus == Focus::Left;
        let mut list = div()
            .id("left-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_hidden()
            .track_scroll(&self.left_scroll)
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                this.wheel_lists(Focus::Left, event);
                cx.stop_propagation();
                cx.notify();
            }));

        let rows = match self.mode {
            Mode::Tests => self.build_test_rows(cx),
            _ => self.build_cohort_rows(cx),
        };
        for row in rows {
            list = list.child(row);
        }

        self.pane_shell(focused)
            .w(px(width))
            .flex_none()
            .child(self.pane_title(title, count, focused))
            .child(list)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(10.))
                    .py(px(6.))
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(div().text_size(px(10.)).text_color(rgb(DIM)).child(format!(
                        "sort {} · / find · , menu",
                        self.sort_for(Focus::Left).label()
                    ))),
            )
    }

    fn build_cohort_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let order = self.cohort_order();
        if order.is_empty() {
            return vec![empty_row("No cohorts")];
        }
        let mut rows = Vec::with_capacity(order.len());
        for (position, index) in order.iter().enumerate() {
            let selected = position == self.left_cursor;
            if selected {
                self.left_scroll.scroll_to_item(position);
            }
            let cohort = &self.state.cohorts[*index];
            rows.push(self.cohort_row(cohort, position, selected, cx));
        }
        rows
    }

    fn cohort_row(
        &self,
        cohort: &Cohort,
        position: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let warn = if !cohort.valid {
            Some(format!("⚠ {}", cohort.issues.len()))
        } else {
            None
        };
        let (test, date, publish, force) = cohort.manifest.as_ref().map_or_else(
            || ("—".to_string(), "—".to_string(), false, false),
            |manifest| {
                (
                    manifest.test.clone().unwrap_or_else(|| "—".to_string()),
                    manifest.date.clone().unwrap_or_else(|| "—".to_string()),
                    manifest.publish,
                    manifest.force_publish,
                )
            },
        );

        let mut row = div()
            .id(("cohort", position))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(10.))
            .py(px(7.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.click_left_row(position, event.click_count(), cx);
            }));
        if selected {
            row = row
                .bg(rgb(SELECTED_BG))
                .border_l_2()
                .border_color(rgb(ACCENT));
        } else {
            row = row.hover(|style| style.bg(rgb(HOVER_BG)));
        }

        let name_color = if !cohort.valid {
            rgb(DIM)
        } else if selected {
            rgb(SELECTED_TEXT)
        } else {
            rgb(TEXT)
        };
        let name_row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(name_color)
                    .truncate()
                    .child(format!("{} / {}", cohort.class, cohort.name)),
            )
            .when_some(warn, |this, warn| this.child(chip(warn, YELLOW, CHIP_TEXT)));

        row.child(name_row)
            .child(meta(format!("test {test} · {date}")))
            .child(meta(format!(
                "publish {} · force {} · ans {} · corr {} · class {}",
                on_off(publish),
                on_off(force),
                cohort.answer_count,
                cohort.correction_count,
                cohort.class_size
            )))
            .when_some(cohort.issues.first(), |this, issue| {
                this.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(RED))
                        .truncate()
                        .child(format!("⚠ {issue}")),
                )
            })
            .into_any_element()
    }

    fn build_test_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let order = self.test_order();
        if order.is_empty() {
            return vec![empty_row("No tests")];
        }
        let mut rows = Vec::with_capacity(order.len());
        for (position, index) in order.iter().enumerate() {
            let selected = position == self.left_cursor;
            if selected {
                self.left_scroll.scroll_to_item(position);
            }
            let test = &self.state.tests[*index];
            rows.push(self.test_row(test, position, selected, cx));
        }
        rows
    }

    fn test_row(
        &self,
        test: &Test,
        position: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sets: Vec<&str> = test.sets.iter().map(|set| set.name.as_str()).collect();
        let sets = if sets.is_empty() {
            "—".to_string()
        } else {
            sets.join(", ")
        };
        let mut row = div()
            .id(("test", position))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(10.))
            .py(px(7.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.click_left_row(position, event.click_count(), cx);
            }));
        if selected {
            row = row
                .bg(rgb(SELECTED_BG))
                .border_l_2()
                .border_color(rgb(ACCENT));
        } else {
            row = row.hover(|style| style.bg(rgb(HOVER_BG)));
        }

        let name_row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if !test.valid {
                        rgb(DIM)
                    } else if selected {
                        rgb(SELECTED_TEXT)
                    } else {
                        rgb(TEXT)
                    })
                    .truncate()
                    .child(test.name.clone()),
            )
            .when(!test.valid, |this| {
                this.child(chip(format!("⚠ {}", test.issues.len()), YELLOW, CHIP_TEXT))
            });

        let mut row = row.child(name_row).child(meta(format!("sets: {sets}")));
        for set in test.sets.iter().take(4) {
            row = row.child(meta(format!(
                "  {} · max {} · lode {}",
                set.name,
                format_points(Some(set.max_points)),
                format_points(Some(set.laude_threshold))
            )));
        }
        if test.sets.len() > 4 {
            row = row.child(meta("  …"));
        }
        row.child(meta(format!(
            "{} students · {} classes",
            test.students_count, test.class_count
        )))
        .when_some(test.issues.first(), |this, issue| {
            this.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(RED))
                    .truncate()
                    .child(format!("⚠ {issue}")),
            )
        })
        .into_any_element()
    }

    fn render_right_pane(&mut self, cx: &mut Context<Self>) -> Div {
        let focused = self.focus == Focus::Right;
        let (title, detail) = match self.mode {
            Mode::Tests => {
                let title = self
                    .selected_test()
                    .map(|test| format!("Students · {}", test.name))
                    .unwrap_or_else(|| "Students".to_string());
                let detail = self.attempt_detail();
                (title, detail)
            }
            _ => {
                let title = self
                    .selected_cohort()
                    .map(|cohort| format!("Students · {}/{}", cohort.class, cohort.name))
                    .unwrap_or_else(|| "Students".to_string());
                let detail = self.student_detail();
                (title, detail)
            }
        };
        let count = self.right_count();
        let mut list = div()
            .id("right-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_hidden()
            .track_scroll(&self.right_scroll)
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                this.wheel_lists(Focus::Right, event);
                cx.stop_propagation();
                cx.notify();
            }));

        let rows = match self.mode {
            Mode::Tests => self.build_attempt_rows(cx),
            _ => self.build_student_rows(cx),
        };
        for row in rows {
            list = list.child(row);
        }

        let detail = div()
            .flex_shrink_0()
            .px(px(12.))
            .py(px(9.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .children(detail);

        self.pane_shell(focused)
            .flex_1()
            .child(self.pane_title(title, count, focused))
            .child(detail)
            .child(subtle_rule())
            .child(list)
    }

    fn student_detail(&mut self) -> Vec<AnyElement> {
        let Some(student) = self.selected_student() else {
            return vec![dim_line("Select a student")];
        };
        let mut lines = vec![
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(student.display_name.clone()),
                )
                .child(meta(format!("{}/{}", student.class, student.cohort)))
                .into_any_element(),
        ];

        if !student.has_correction {
            lines.push(dim_line("No correction — answers only"));
            if let Some(answer_dir) = &student.answer_dir {
                lines.push(dim_line(format!("answers: {answer_dir}")));
            }
            return lines;
        }

        let effective = pointer_string(&student.effective_test);
        lines.push(
            meta(format!(
                "set {} · test {}",
                dash(&pointer_string(&student.set)),
                dash(&effective)
            ))
            .into_any_element(),
        );
        lines.push(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!(
                            "TOTAL {}",
                            total_label(student.total, student.max_points)
                        )),
                )
                .child(grade_tag(
                    student.grade,
                    student.grade_max,
                    student.lode.unwrap_or(false),
                ))
                .into_any_element(),
        );

        for override_ in student.overrides.iter().take(3) {
            lines.push(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(MAGENTA))
                    .truncate()
                    .child(format!(
                        "⚑ {}: {} → {}",
                        override_.field,
                        value_string(&override_.manifest_value),
                        value_string(&override_.correction_value)
                    ))
                    .into_any_element(),
            );
        }
        if student.overrides.len() > 3 {
            lines.push(dim_line(format!(
                "  +{} more overrides",
                student.overrides.len() - 3
            )));
        }
        if let Some(issue) = student.issues.first() {
            lines.push(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(RED))
                    .truncate()
                    .child(format!("⚠ {issue}"))
                    .into_any_element(),
            );
        }
        lines
    }

    fn attempt_detail(&mut self) -> Vec<AnyElement> {
        let Some(attempt) = self.selected_attempt() else {
            return vec![dim_line("Select a student")];
        };
        let mut lines = vec![
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(attempt.display_name.clone()),
                )
                .child(meta(format!("{}/{}", attempt.class, attempt.cohort)))
                .into_any_element(),
        ];
        if !attempt.has_correction {
            lines.push(dim_line("No correction — answers only"));
            if let Some(answer_dir) = &attempt.answer_dir {
                lines.push(dim_line(format!("answers: {answer_dir}")));
            }
            return lines;
        }
        lines.push(
            meta(format!(
                "set {} · via {}",
                dash(&pointer_string(&attempt.set)),
                attempt.via
            ))
            .into_any_element(),
        );
        lines.push(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!(
                            "TOTAL {}",
                            total_label(attempt.total, attempt.max_points)
                        )),
                )
                .child(grade_tag(
                    attempt.grade,
                    attempt.grade_max,
                    attempt.lode.unwrap_or(false),
                ))
                .into_any_element(),
        );
        for override_ in attempt.overrides.iter().take(3) {
            lines.push(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(MAGENTA))
                    .truncate()
                    .child(format!(
                        "⚑ {}: {} → {}",
                        override_.field,
                        value_string(&override_.manifest_value),
                        value_string(&override_.correction_value)
                    ))
                    .into_any_element(),
            );
        }
        if let Some(issue) = attempt.issues.first() {
            lines.push(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(RED))
                    .truncate()
                    .child(format!("⚠ {issue}"))
                    .into_any_element(),
            );
        }
        lines
    }

    fn build_student_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(cohort) = self.selected_cohort() else {
            return vec![empty_row("Select a cohort")];
        };
        let corrections = cohort
            .students
            .iter()
            .filter(|student| student.has_correction)
            .count();
        let answers = cohort.students.len().saturating_sub(corrections);
        let order = self.student_order();
        let mut rows = Vec::with_capacity(order.len() + 2);
        let mut child_index = 0;
        rows.push(section_row(format!("CORREZIONI ({corrections})")));
        child_index += 1;
        let mut added_answers = false;
        for (position, index) in order.iter().enumerate() {
            if position == corrections && !added_answers {
                rows.push(section_row(format!("SENZA CORREZIONE ({answers})")));
                child_index += 1;
                added_answers = true;
            }
            let selected = position == self.right_cursor;
            if selected {
                self.right_scroll.scroll_to_item(child_index);
            }
            let student = &cohort.students[*index];
            rows.push(self.student_row(student, position, selected, cx));
            child_index += 1;
        }
        if !added_answers {
            rows.push(section_row(format!("SENZA CORREZIONE ({answers})")));
        }
        if cohort.students.is_empty() {
            rows.push(empty_row("No students"));
        }
        rows
    }

    fn student_row(
        &self,
        student: &Student,
        position: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name_line = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if !student.valid {
                        rgb(DIM)
                    } else if selected {
                        rgb(SELECTED_TEXT)
                    } else {
                        rgb(TEXT)
                    })
                    .truncate()
                    .child(student.display_name.clone()),
            )
            .when(student.test_override, |this| {
                this.child(chip("override", MAGENTA, CHIP_TEXT))
            })
            .when(!student.valid, |this| {
                this.child(chip("⚠", YELLOW, CHIP_TEXT))
            });

        let detail_line = if student.has_correction {
            let details = format!(
                "set {} · {}",
                dash(&pointer_string(&student.set)),
                total_label(student.total, student.max_points)
            );
            grade_tag_line(
                student.grade,
                student.grade_max,
                student.lode.unwrap_or(false),
                details,
            )
        } else {
            meta("no correction · answers only")
        };

        let mut row = div()
            .id(("student", position))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(12.))
            .py(px(6.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.click_right_row(position, event.click_count(), cx);
            }));
        if selected {
            row = row
                .bg(rgb(SELECTED_BG))
                .border_l_2()
                .border_color(rgb(ACCENT));
        } else {
            row = row.hover(|style| style.bg(rgb(HOVER_BG)));
        }
        row.child(name_line).child(detail_line).into_any_element()
    }

    fn build_attempt_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(test) = self.selected_test() else {
            return vec![empty_row("Select a test")];
        };
        let manifest_count = test
            .attempts
            .iter()
            .filter(|attempt| attempt.via != "override")
            .count();
        let override_count = test.attempts.len().saturating_sub(manifest_count);
        let order = self.attempt_order();
        let mut rows = Vec::with_capacity(order.len() + 8);
        let mut child_index = 0;

        for (via, label, count) in [
            ("manifest", "TOOK IT · COHORT MANIFEST", manifest_count),
            ("override", "TOOK IT · CORRECTION OVERRIDE", override_count),
        ] {
            if count == 0 {
                continue;
            }
            rows.push(section_row(format!("{label} ({count})")));
            child_index += 1;
            let mut last_cohort = String::new();
            for (position, index) in order.iter().enumerate() {
                let attempt = &test.attempts[*index];
                if attempt.via != via {
                    continue;
                }
                let cohort_key = format!("{}/{}", attempt.class, attempt.cohort);
                if cohort_key != last_cohort {
                    last_cohort = cohort_key;
                    rows.push(
                        meta_indented(format!(
                            "{} · {}",
                            attempt.class.to_uppercase(),
                            attempt.cohort
                        ))
                        .into_any_element(),
                    );
                    child_index += 1;
                }
                let selected = position == self.right_cursor;
                if selected {
                    self.right_scroll.scroll_to_item(child_index);
                }
                rows.push(self.attempt_row(attempt, position, selected, cx));
                child_index += 1;
            }
        }
        if test.attempts.is_empty() {
            rows.push(empty_row("No students"));
        }
        rows
    }

    fn attempt_row(
        &self,
        attempt: &Attempt,
        position: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div()
            .id(("attempt", position))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(12.))
            .py(px(5.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.click_right_row(position, event.click_count(), cx);
            }));
        if selected {
            row = row
                .bg(rgb(SELECTED_BG))
                .border_l_2()
                .border_color(rgb(ACCENT));
        } else {
            row = row.hover(|style| style.bg(rgb(HOVER_BG)));
        }

        if !attempt.has_correction {
            return row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(if selected {
                                    rgb(SELECTED_TEXT)
                                } else {
                                    rgb(TEXT)
                                })
                                .truncate()
                                .child(attempt.display_name.clone()),
                        )
                        .child(dim_chip("no correction")),
                )
                .child(meta("answers only"))
                .into_any_element();
        }

        let name_line = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if !attempt.valid {
                        rgb(DIM)
                    } else if selected {
                        rgb(SELECTED_TEXT)
                    } else {
                        rgb(TEXT)
                    })
                    .truncate()
                    .child(attempt.display_name.clone()),
            )
            .when(attempt.test_override, |this| {
                this.child(chip("override", MAGENTA, CHIP_TEXT))
            })
            .when(!attempt.valid, |this| {
                this.child(chip("⚠", YELLOW, CHIP_TEXT))
            });

        let line = if attempt.valid {
            grade_tag_line(
                attempt.grade,
                attempt.grade_max,
                attempt.lode.unwrap_or(false),
                format!(
                    "set {} · {}",
                    dash(&pointer_string(&attempt.set)),
                    total_label(attempt.total, attempt.max_points)
                ),
            )
        } else {
            meta("correction invalid")
        };
        row.child(name_line).child(line).into_any_element()
    }

    // ------------------------------------------------------------------
    // Grades
    // ------------------------------------------------------------------

    fn render_grades_body(
        &mut self,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(data) = self.grade_data.clone() else {
            return centered("No grades");
        };
        if data.classes.is_empty() {
            return centered("No grades");
        }
        self.grades.class = self.grades.class.min(data.classes.len() - 1);
        let class = &data.classes[self.grades.class];

        let class_bar = self.render_grade_class_bar(&data.classes, cx);
        let side_width = if self.grades_panel_open && width >= 980.0 {
            300.0
        } else {
            0.0
        };
        let calendar_width = if side_width > 0.0 {
            (width - side_width - 22.0).max(420.0)
        } else {
            width - 24.0
        };

        let calendar = self.render_grade_calendar(class, calendar_width, height - 42.0, cx);
        let mut body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .child(class_bar);
        let content = if side_width > 0.0 {
            let side = self.render_grade_side_panel(class, side_width);
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .gap(px(10.))
                .child(calendar)
                .child(side)
        } else {
            div().flex().flex_row().flex_1().min_h_0().child(calendar)
        };
        body = body.child(content);
        body.into_any_element()
    }

    fn render_grade_class_bar(&self, classes: &[GradeClassData], cx: &mut Context<Self>) -> Div {
        let mut bar = div()
            .flex()
            .items_center()
            .h(px(34.))
            .gap(px(6.))
            .child(section_title("CLASSES"));
        for (index, class) in classes.iter().enumerate() {
            let active = index == self.grades.class;
            let mut class_chip = div()
                .id(("grade-class", index))
                .flex()
                .items_center()
                .h(px(24.))
                .px(px(9.))
                .rounded(px(5.))
                .cursor_pointer()
                .text_size(px(12.))
                .child(class.name.clone());
            if active {
                class_chip = class_chip
                    .bg(rgb(ACCENT))
                    .text_color(rgb(CHIP_TEXT))
                    .font_weight(gpui::FontWeight::SEMIBOLD);
            } else {
                class_chip = class_chip
                    .text_color(rgb(DIM))
                    .hover(|style| style.bg(rgb(HOVER_BG)).text_color(rgb(TEXT)));
            }
            bar = bar.child(class_chip.on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.click_grade_class(index);
                    cx.notify();
                },
            )));
        }
        bar
    }

    fn render_grade_calendar(
        &mut self,
        class: &GradeClassData,
        width: f32,
        body_height: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let months = self.grade_months_for(class).to_vec();
        let mut pane = self.pane_shell(true).flex_1();
        pane = pane.child(self.pane_title(
            format!("Grades · {}", class.name),
            class.students.len(),
            true,
        ));

        if months.is_empty() || class.students.is_empty() {
            return pane.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(DIM))
                    .child("No grades in this class"),
            );
        }

        self.grades.month = self.grades.month.min(months.len() - 1);
        let inner_width = width - 24.0;
        let month_avail = (inner_width - GRADE_NAME_W - 12.0).max(80.0);
        let month_widths: Vec<f32> = months
            .iter()
            .map(|month| month_width(month, &self.grade_month_cohorts(class, &month.key)))
            .collect();
        let (start, end) = visible_months(&month_widths, self.grades.month, month_avail);
        let visible: Vec<(usize, &GradeMonth)> = months[start..end]
            .iter()
            .enumerate()
            .map(|(offset, month)| (start + offset, month))
            .collect();

        let rows_visible =
            (((body_height - PANE_TITLE_H - 82.0) / GRADE_ROW_H).floor() as usize).max(1);
        let row_start = self
            .grades
            .row
            .saturating_sub(rows_visible.saturating_sub(1) / 2)
            .min(class.students.len().saturating_sub(rows_visible));
        let row_end = (row_start + rows_visible).min(class.students.len());

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(32.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .w(px(GRADE_NAME_W))
                    .px(px(10.))
                    .text_size(px(10.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(CYAN))
                    .child("STUDENT"),
            );
        for (month_index, month) in &visible {
            let month_index = *month_index;
            let active = month_index == self.grades.month;
            let mut cell = div()
                .id(("grade-month", month_index))
                .w(px(month_widths[month_index]))
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .cursor_pointer()
                .text_size(px(10.))
                .text_color(if active { rgb(SELECTED_TEXT) } else { rgb(DIM) })
                .child(month.label.clone());
            if active {
                cell = cell.bg(rgb(SELECTED_BG));
            } else {
                cell = cell.hover(|style| style.bg(rgb(HOVER_BG)));
            }
            header = header.child(cell.on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.click_grade_month(month_index);
                    cx.notify();
                },
            )));
            header = header.child(div().w(px(GRADE_MONTH_GAP)));
        }

        let mut table = div()
            .id("grade-rows")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_hidden()
            .track_scroll(&self.grades_scroll)
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                this.wheel_grades(event);
                cx.stop_propagation();
                cx.notify();
            }));

        for row in row_start..row_end {
            let student = &class.students[row];
            let selected_row = row == self.grades.row;
            if selected_row {
                self.grades_scroll.scroll_to_item(row - row_start);
            }
            let mut name_cell = div()
                .id(("grade-name", row))
                .w(px(GRADE_NAME_W))
                .h(px(GRADE_ROW_H))
                .flex()
                .items_center()
                .px(px(10.))
                .gap(px(6.))
                .cursor_pointer()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(if selected_row {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .text_color(if selected_row {
                            rgb(SELECTED_TEXT)
                        } else {
                            rgb(TEXT)
                        })
                        .truncate()
                        .child(student.name.clone()),
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    this.click_grade_cell(row, this.grades.month, None, event.click_count(), cx);
                }));
            if selected_row && self.cfg.highlight_selected_row {
                name_cell = name_cell.bg(rgb(SELECTED_BG));
            }

            let mut table_row = div()
                .id(("grade-row", row))
                .flex()
                .flex_row()
                .items_center()
                .h(px(GRADE_ROW_H))
                .border_b_1()
                .border_color(rgb(0x252a3d))
                .child(name_cell);

            for (month_index, month) in &visible {
                let month_index = *month_index;
                let events = grades::grade_events(student, &month.key);
                let cohorts = self.grade_month_cohorts(class, &month.key);
                let mut cell = div()
                    .w(px(month_widths[month_index]))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(GRADE_COHORT_GAP));
                for cohort in &cohorts {
                    let cohort_events: Vec<(usize, &GradeEvent)> = events
                        .iter()
                        .enumerate()
                        .filter(|(_, event)| {
                            grades::cohort_key(&event.class, &event.cohort) == cohort.key
                        })
                        .collect();
                    if cohort_events.is_empty() {
                        continue;
                    }
                    let mut group = div().flex().items_center().gap(px(GRADE_CARD_GAP));
                    for (event_index, event) in cohort_events {
                        let selected = selected_row
                            && month_index == self.grades.month
                            && event_index == self.grades.card;
                        group = group.child(self.grade_card(
                            event,
                            cohort.color_index,
                            row,
                            month_index,
                            event_index,
                            selected,
                            cx,
                        ));
                    }
                    cell = cell.child(group);
                }
                table_row = table_row.child(cell);
                table_row = table_row.child(div().w(px(GRADE_MONTH_GAP)));
            }

            table = table.child(table_row);
        }

        pane.child(header).child(table)
    }

    #[allow(clippy::too_many_arguments)]
    fn grade_card(
        &self,
        event: &GradeEvent,
        color_index: usize,
        row: usize,
        month: usize,
        card_index: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (background, foreground, fail) = grade_palette(color_index);
        let text_color = if event.has_grade && event.grade < 6.0 {
            rgb(fail)
        } else {
            rgb(foreground)
        };
        let mut card_el = div()
            .id(("grade-card", row * 100_000 + month * 1_000 + card_index))
            .w(px(GRADE_CARD_W))
            .h(px(GRADE_CARD_H))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .bg(rgb(background))
            .text_size(px(11.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(text_color)
            .cursor_pointer()
            .child(if event.has_grade {
                let mut text = format_grade_value(event.grade);
                if event.lode {
                    text.push('L');
                }
                match event.grade_adjusted.as_str() {
                    "raised" => text.push('↑'),
                    "lowered" => text.push('↓'),
                    _ => {}
                }
                if !event.count_in_stats {
                    text.push('⊘');
                }
                text
            } else {
                "—".to_string()
            });
        if event.is_override {
            card_el = card_el.border_l_2().border_color(rgb(MAGENTA));
        }
        if selected {
            card_el = card_el.border_2().border_color(rgb(0xffffff)).shadow_sm();
        } else {
            card_el = card_el.hover(|style| style.border_1().border_color(rgb(BORDER_FOCUS)));
        }
        card_el.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            cx.stop_propagation();
            this.click_grade_cell(row, month, Some(card_index), event.click_count(), cx);
        }))
    }

    fn render_grade_side_panel(&self, class: &GradeClassData, width: f32) -> Div {
        let mut panel = self.pane_shell(false).w(px(width)).flex_none();
        panel =
            panel.child(self.pane_title("Legend & Stats".to_string(), class.cohorts.len(), false));

        let mut lines = div().flex().flex_col().gap(px(6.)).p(px(12.));
        lines = lines.child(section_title("LEGEND"));
        for cohort in &class.cohorts {
            let (background, _, _) = grade_palette(cohort.color_index);
            lines = lines.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(
                        div()
                            .w(px(10.))
                            .h(px(10.))
                            .rounded(px(2.))
                            .bg(rgb(background)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(TEXT))
                            .truncate()
                            .child(cohort.name.clone()),
                    ),
            );
            if !cohort.main_test.is_empty() {
                lines = lines.child(
                    div()
                        .ml(px(17.))
                        .text_size(px(10.))
                        .text_color(rgb(DIM))
                        .truncate()
                        .child(cohort.main_test.clone()),
                );
            }
        }
        lines = lines
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().w(px(4.)).h(px(16.)).bg(rgb(MAGENTA)))
                    .child(meta("override test")),
            )
            .child(meta("⊘ not counted in stats · ↑ min grade · ↓ max grade"))
            .child(subtle_rule());

        let Some(student) = class.students.get(self.grades.row) else {
            return panel.child(lines.child(dim_line("No student selected")));
        };
        let mut events = Vec::new();
        for month in self.grade_months_for(class) {
            events.extend_from_slice(grades::grade_events(student, &month.key));
        }
        let stats = grades::compute_stats(&events);
        lines = lines
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .truncate()
                    .child(student.name.clone()),
            )
            .child(meta(format!("{} · {}", class.name, student.slug)))
            .child(section_title("STUDENT STATS"));
        if stats.count == 0 {
            lines = lines.child(dim_line("No grades"));
        } else {
            lines = lines
                .child(stat_line("Tests", stats.count.to_string()))
                .child(stat_line(
                    "Average",
                    format!("{}/10", format_stat(stats.average)),
                ))
                .child(stat_line("Std dev", format_stat(stats.std_dev)))
                .child(stat_line(
                    "Min / Max",
                    format!("{} / {}", format_stat(stats.min), format_stat(stats.max)),
                ))
                .child(stat_line("Failing", stats.failing.to_string()));
            if stats.lode > 0 {
                lines = lines.child(stat_line("Lode", stats.lode.to_string()));
            }
        }

        if let Some(event) = events.get(self.grades.card) {
            lines = lines
                .child(subtle_rule())
                .child(section_title("SELECTED TEST"))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .truncate()
                        .child(event.test_name.clone()),
                )
                .child(meta(format!("{} · {}", event.cohort, event.date)))
                .child(meta(format!("set {}", dash(&event.set))))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(meta("Grade"))
                        .child(grade_tag_value(event.grade, event.has_grade, event.lode)),
                );
            if !event.grade_adjusted.is_empty() && event.grade_adjusted != "override" {
                lines = lines.child(meta(format!(
                    "converted {} → {}",
                    format_stat(event.grade_converted),
                    format_stat(event.grade)
                )));
            }
            if event.is_override {
                lines = lines.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(MAGENTA))
                        .child("▎ override test"),
                );
            }
            if event.grade_override {
                let mut note = "override grade".to_string();
                if !event.grade_override_reason.is_empty() {
                    note.push_str(": ");
                    note.push_str(&event.grade_override_reason);
                }
                lines = lines.child(meta(note));
            }
            if !event.count_in_stats {
                lines = lines.child(meta("⊘ not counted in stats"));
            }
        }

        panel.child(lines)
    }

    // ------------------------------------------------------------------
    // Modals
    // ------------------------------------------------------------------

    fn render_modal(&self, width: f32, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let overlay = self
            .overlay
            .as_ref()
            .map(|overlay| self.render_overlay_modal(overlay, width, height));
        let picker = self
            .picker
            .as_ref()
            .map(|picker| self.render_picker_modal(picker, width, height, cx));
        let finder = self
            .finder
            .as_ref()
            .map(|finder| self.render_finder_modal(finder, width, height, cx));

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000a8))
            .id("modal-backdrop")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.overlay = None;
                this.picker = None;
                this.finder = None;
                cx.notify();
            }))
            .child(
                overlay
                    .or(picker)
                    .or(finder)
                    .unwrap_or_else(|| div().into_any_element()),
            )
            .into_any_element()
    }

    fn modal_shell(&self, title: &str, width: f32, height: f32) -> gpui::Stateful<Div> {
        div()
            .flex()
            .flex_col()
            .w(px(width))
            .max_h(px(height))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER_FOCUS))
            .shadow_lg()
            .id("modal-shell")
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(14.))
                    .h(px(38.))
                    .bg(rgb(TITLE_BG))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(ACCENT))
                            .child(title.to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(keycap("esc"))
                            .child(meta("close")),
                    ),
            )
    }

    fn render_overlay_modal(
        &self,
        overlay: &super::Overlay,
        width: f32,
        height: f32,
    ) -> AnyElement {
        let modal_width = width.clamp(420.0, 900.0);
        let modal_height = height.clamp(300.0, 760.0);
        let color = if overlay.is_error { RED } else { TEXT };
        let mut content = div()
            .id("overlay-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .scrollbar_width(px(8.))
            .track_scroll(&overlay.scroll);
        if overlay.offset > 0 {
            // ScrollHandle expects direct children; line indices correspond to
            // the offset maintained by the keyboard handler.
            overlay.scroll.scroll_to_item(overlay.offset);
        }
        for line in &overlay.lines {
            content = content.child(self.help_line(line, color));
        }

        self.modal_shell(&overlay.title, modal_width - 24.0, modal_height)
            .w(px(modal_width))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(if let Some(path) = &overlay.edit_path {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(keycap("e"))
                            .child(meta(format!(
                                "edit {}",
                                Path::new(path)
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or(path)
                            )))
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(DIM))
                            .child("↑↓ scroll · esc close")
                            .into_any_element()
                    }),
            )
            .child(content)
            .into_any_element()
    }

    fn help_line(&self, line: &str, color: u32) -> Div {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() > 16 && chars[0] == ' ' && chars[1] == ' ' {
            let key: String = chars[2..16].iter().collect();
            let description: String = chars[16..].iter().collect();
            return div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(2.))
                .child(
                    div()
                        .w(px(180.))
                        .text_size(px(11.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(ACCENT))
                        .child(key.trim().to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(TEXT))
                        .child(description.trim_start().to_string()),
                );
        }
        if line.is_empty() {
            return div().h(px(6.));
        }
        if line.ends_with("connection") {
            return div()
                .px(px(14.))
                .py(px(3.))
                .child(section_title(line.to_string()));
        }
        if !line.starts_with(' ') && !line.contains(":") {
            return div()
                .px(px(14.))
                .py(px(3.))
                .child(section_title(line.to_string()));
        }
        div()
            .px(px(14.))
            .py(px(2.))
            .text_size(px(12.))
            .text_color(if color == RED { rgb(RED) } else { rgb(DIM) })
            .child(line.to_string())
    }

    fn render_picker_modal(
        &self,
        picker: &super::Picker,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let modal_width = width.clamp(360.0, 760.0);
        let modal_height = height.clamp(220.0, 560.0);
        if !picker.items.is_empty() {
            picker
                .scroll
                .scroll_to_item(picker.cursor.min(picker.items.len() - 1));
        }
        let mut content = div()
            .id("picker-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .scrollbar_width(px(8.))
            .track_scroll(&picker.scroll);
        for (index, item) in picker.items.iter().enumerate() {
            let selected = index == picker.cursor;
            let mut row = div()
                .id(("picker-item", index))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(8.))
                .cursor_pointer()
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .w(px(22.))
                        .text_size(px(11.))
                        .text_color(rgb(DIM))
                        .child(format!("{}", index + 1)),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(if selected {
                            rgb(SELECTED_TEXT)
                        } else {
                            rgb(TEXT)
                        })
                        .child(item.label.clone()),
                );
            if selected {
                row = row
                    .bg(rgb(SELECTED_BG))
                    .border_l_2()
                    .border_color(rgb(ACCENT));
            } else {
                row = row.hover(|style| style.bg(rgb(HOVER_BG)));
            }
            content = content.child(row.on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if let Some(picker) = this.picker.as_mut() {
                        picker.cursor = index;
                    }
                    this.confirm_picker(cx);
                    cx.notify();
                },
            )));
        }

        let instruction = if picker.kind == PickerKind::Sort {
            "↑/↓ or number/letter · enter confirm · esc cancel"
        } else {
            "↑/↓ choose · enter confirm · esc cancel"
        };
        self.modal_shell(&picker.title, modal_width, modal_height)
            .child(
                div()
                    .px(px(14.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(11.))
                    .text_color(rgb(DIM))
                    .child(instruction),
            )
            .child(content)
            .into_any_element()
    }

    fn render_finder_modal(
        &self,
        finder: &super::Finder,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let modal_width = width.clamp(420.0, 760.0);
        let modal_height = height.clamp(280.0, 700.0);
        let entries = self.finder_entries(finder.target);
        let label_for = |position: usize| {
            entries
                .iter()
                .find(|entry| entry.position == position)
                .map(|entry| entry.label.clone())
                .unwrap_or_default()
        };

        let mut results = div()
            .id("finder-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .scrollbar_width(px(8.))
            .track_scroll(&finder.scroll);
        if !finder.matches.is_empty() {
            finder
                .scroll
                .scroll_to_item(finder.cursor.min(finder.matches.len() - 1));
        }
        for (index, position) in finder.matches.iter().enumerate() {
            let selected = index == finder.cursor;
            let label = label_for(*position);
            let mut row = div()
                .id(("finder-result", index))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(14.))
                .py(px(6.))
                .cursor_pointer()
                .child(
                    div()
                        .w(px(46.))
                        .text_size(px(10.))
                        .text_color(rgb(DIM))
                        .child(format!("#{}", *position + 1)),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(if selected {
                            rgb(SELECTED_TEXT)
                        } else {
                            rgb(TEXT)
                        })
                        .truncate()
                        .child(label),
                );
            if selected {
                row = row
                    .bg(rgb(SELECTED_BG))
                    .border_l_2()
                    .border_color(rgb(ACCENT));
            } else {
                row = row.hover(|style| style.bg(rgb(HOVER_BG)));
            }
            results = results.child(row.on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if let Some(finder) = this.finder.as_mut() {
                        finder.cursor = index;
                    }
                    this.confirm_finder();
                    cx.notify();
                },
            )));
        }
        if finder.matches.is_empty() {
            results = results.child(
                div()
                    .px(px(14.))
                    .py(px(12.))
                    .text_color(rgb(DIM))
                    .child("no matches"),
            );
        }

        let search = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(14.))
            .py(px(8.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(div().text_size(px(16.)).text_color(rgb(ACCENT)).child("›"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .text_size(px(14.))
                    .child(finder.query.clone()),
            )
            .child(div().w(px(2.)).h(px(16.)).bg(rgb(ACCENT)))
            .child(
                div()
                    .ml(px(8.))
                    .text_size(px(10.))
                    .text_color(rgb(DIM))
                    .child(format!(
                        "{} match{} · {}",
                        finder.matches.len(),
                        if finder.matches.len() == 1 { "" } else { "es" },
                        self.context_name_for(finder.target)
                    )),
            );

        self.modal_shell(
            &format!("Find · {}", self.context_name_for(finder.target)),
            modal_width,
            modal_height,
        )
        .child(search)
        .child(results)
        .into_any_element()
    }
}

fn meta(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .text_color(rgb(DIM))
        .truncate()
        .child(text.into())
}

fn meta_indented(text: impl Into<SharedString>) -> Div {
    div()
        .px(px(22.))
        .py(px(4.))
        .text_size(px(10.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(CYAN))
        .truncate()
        .child(text.into())
}

fn dim_line(text: impl Into<SharedString>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(rgb(DIM))
        .child(text.into())
        .into_any_element()
}

fn empty_row(text: &str) -> AnyElement {
    div()
        .px(px(12.))
        .py(px(12.))
        .text_size(px(12.))
        .text_color(rgb(DIM))
        .child(text.to_string())
        .into_any_element()
}

fn section_row(text: String) -> AnyElement {
    div()
        .px(px(12.))
        .py(px(5.))
        .bg(rgb(TITLE_BG))
        .text_size(px(10.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(CYAN))
        .child(text)
        .into_any_element()
}

fn centered(text: &str) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(DIM))
        .child(text.to_string())
        .into_any_element()
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn dash(value: &str) -> String {
    if value.is_empty() {
        "—".to_string()
    } else {
        value.to_string()
    }
}

fn total_label(total: Option<f64>, max_points: Option<f64>) -> String {
    match (total, max_points) {
        (Some(total), Some(max)) => format!(
            "{}/{}",
            format_points(Some(total)),
            format_points(Some(max))
        ),
        _ => "—".to_string(),
    }
}

fn grade_label(grade: Option<f64>, grade_max: Option<f64>, lode: bool) -> String {
    let Some(grade) = grade else {
        return "—".to_string();
    };
    let max = grade_max.unwrap_or(10.0);
    let mut label = format!("{}/{}", format_grade(Some(grade)), format_points(Some(max)));
    if lode {
        label.push_str(" e lode");
    }
    label
}

fn grade_tag(grade: Option<f64>, grade_max: Option<f64>, lode: bool) -> Div {
    let Some(value) = grade else {
        return dim_chip("no grade");
    };
    let label = format!("voto {}", grade_label(grade, grade_max, lode));
    if value < 6.0 {
        chip(label, RED, CHIP_TEXT)
    } else {
        chip(label, GREEN, CHIP_TEXT)
    }
}

fn grade_tag_line(grade: Option<f64>, grade_max: Option<f64>, lode: bool, details: String) -> Div {
    if grade.is_none() {
        return meta(details);
    }
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(grade_tag(grade, grade_max, lode))
        .child(meta(details))
}

fn grade_tag_value(grade: f64, has_grade: bool, lode: bool) -> Div {
    if !has_grade {
        return dim_chip("—");
    }
    let label = format!(
        "{}{}",
        format_grade_value(grade),
        if lode { "L" } else { "" }
    );
    if grade < 6.0 {
        chip(label, RED, CHIP_TEXT)
    } else {
        chip(label, GREEN, CHIP_TEXT)
    }
}

fn stat_line(label: &str, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(DIM))
                .child(label.to_string()),
        )
        .child(div().text_size(px(12.)).text_color(rgb(TEXT)).child(value))
}

fn month_width(month: &GradeMonth, cohorts: &[grades::GradeMonthCohort]) -> f32 {
    let label_width = month.label.chars().count() as f32 * 7.0 + 18.0;
    let group: f32 = cohorts
        .iter()
        .map(|cohort| {
            let slots = cohort.slots.max(1) as f32;
            slots * GRADE_CARD_W + (slots - 1.0) * GRADE_CARD_GAP
        })
        .sum::<f32>()
        + cohorts.len().saturating_sub(1) as f32 * GRADE_COHORT_GAP;
    label_width.max(group + 12.0).max(64.0)
}

fn visible_months(widths: &[f32], selected: usize, available: f32) -> (usize, usize) {
    if widths.is_empty() {
        return (0, 0);
    }
    let selected = selected.min(widths.len() - 1);
    let mut start = selected;
    let mut end = selected + 1;
    let mut used = widths[selected];
    loop {
        let mut added = false;
        if end < widths.len() && used + GRADE_MONTH_GAP + widths[end] <= available {
            used += GRADE_MONTH_GAP + widths[end];
            end += 1;
            added = true;
        }
        if start > 0 && used + GRADE_MONTH_GAP + widths[start - 1] <= available {
            used += GRADE_MONTH_GAP + widths[start - 1];
            start -= 1;
            added = true;
        }
        if !added {
            break;
        }
    }
    (start, end)
}

fn grade_palette(index: usize) -> (u32, u32, u32) {
    const PALETTE: [(u32, u32); 10] = [
        (0x1e3a5f, 0xe6edf3),
        (0x1f4d2e, 0xe6f4ea),
        (0x5c4a00, 0xfff4d6),
        (0x3b2b5e, 0xefe7ff),
        (0x0f4c5c, 0xe0f7fa),
        (0x5a3200, 0xfff0e0),
        (0x174a3a, 0xe0fff5),
        (0x2c2b6b, 0xe8e7ff),
        (0x4a3a1e, 0xfff6e0),
        (0x5a1f3a, 0xffe6f0),
    ];
    let (background, foreground) = PALETTE[index % PALETTE.len()];
    (background, foreground, RED)
}
