//! Keyboard reference shown by `?` / F1.

use super::{Focus, Mode, Overlay};

struct Section {
    title: &'static str,
    hints: &'static [(&'static str, &'static str)],
}

const GLOBAL: Section = Section {
    title: "Global",
    hints: &[
        ("↑/↓ j/k", "move the cursor"),
        ("tab / ←/→", "switch pane (grades: cycle test cards)"),
        ("enter", "focus the right pane / open the selected item"),
        ("/ or ctrl+f", "fuzzy find in the focused pane"),
        (",", "sort the focused list"),
        ("ctrl+o", "go back to the previous view/location"),
        ("ctrl+i", "go forward (ctrl+n also works)"),
        ("1 / 2 / 3", "corrections / tests / grades"),
        ("r or ctrl+r", "reload the snapshot"),
        ("g", "prefix: s shell · x files · t tests · g top"),
        ("mouse", "click a row to select, click again to open"),
        ("", "double-click opens immediately; wheel moves the cursor"),
        ("? or F1", "toggle this help"),
        ("q / ctrl+c", "quit"),
        ("esc", "close overlay / cancel g"),
    ],
};

const CORRECTIONS_LEFT: Section = Section {
    title: "Corrections · left",
    hints: &[
        ("enter", "focus the student list"),
        ("s", "compile/watch stats.typ + zathura"),
        ("t", "compile/watch the manifest test + zathura"),
        ("gt", "tests mode at the manifest test"),
        ("e", "edit manifest.json"),
        ("gs", "shell in the cohort directory"),
        ("gx", "file manager in the cohort directory"),
    ],
};

const CORRECTIONS_RIGHT: Section = Section {
    title: "Corrections · right",
    hints: &[
        ("enter", "compile/watch correction + zathura + editor"),
        ("s", "compile/watch stats.typ for this cohort"),
        ("t", "compile/watch the effective test + zathura"),
        ("gt", "tests mode at the effective test (override-aware)"),
        ("e", "edit correction.json"),
        ("gs", "shell in the cohort directory"),
        ("gx", "file manager in the cohort directory"),
    ],
};

const TESTS_LEFT: Section = Section {
    title: "Tests · left",
    hints: &[
        ("enter", "focus the student list"),
        ("c", "compile/watch the test (set picker when >1)"),
        ("e", "edit the test descriptor"),
        ("gs", "shell in the test directory"),
        ("gx", "file manager in the test directory"),
    ],
};

const TESTS_RIGHT: Section = Section {
    title: "Tests · right",
    hints: &[
        ("enter", "compile/watch correction + zathura + editor"),
        ("t", "compile/watch the test set taken by this student"),
        ("e", "edit correction.json"),
        ("gs", "shell in the cohort directory"),
        ("gx", "file manager in the cohort directory"),
    ],
};

const GRADES: Section = Section {
    title: "Grades",
    hints: &[
        ("[ / ]", "previous / next class"),
        ("H / L", "previous / next month"),
        ("←/→ h/l", "previous / next grade (same student)"),
        ("0 / $", "first / last grade of the selected student"),
        ("↑/↓ j/k", "previous / next student"),
        ("K / J", "move 5 students up / down"),
        ("tab", "cycle tests inside the selected month cell"),
        ("enter", "compile/watch correction + zathura + editor"),
        ("e", "edit correction.json"),
        ("t", "open the corresponding test tab"),
        ("c", "open the corresponding correction tab"),
        ("s", "toggle the legend + stats panel"),
        ("x", "toggle empty months"),
        ("mouse", "click a card to select, double-click to open"),
    ],
};

impl super::DidatticaApp {
    pub fn help_overlay(&self) -> Overlay {
        let mut sections = vec![GLOBAL];
        match self.mode {
            Mode::Grades => {
                sections.push(GRADES);
            }
            Mode::Tests => {
                if self.focus == Focus::Left {
                    sections.push(TESTS_LEFT);
                    sections.push(TESTS_RIGHT);
                } else {
                    sections.push(TESTS_RIGHT);
                    sections.push(TESTS_LEFT);
                }
                sections.push(CORRECTIONS_LEFT);
                sections.push(CORRECTIONS_RIGHT);
            }
            Mode::Corrections => {
                if self.focus == Focus::Left {
                    sections.push(CORRECTIONS_LEFT);
                    sections.push(CORRECTIONS_RIGHT);
                } else {
                    sections.push(CORRECTIONS_RIGHT);
                    sections.push(CORRECTIONS_LEFT);
                }
                sections.push(TESTS_LEFT);
                sections.push(TESTS_RIGHT);
            }
        }
        if self.mode != Mode::Grades {
            sections.push(GRADES);
        }

        let mut lines = vec![
            format!("Context: {}", self.context_name()),
            String::new(),
            "Invalid entries are dimmed with a ⚠ count. Overrides are marked ⚑.".to_string(),
            "Zathura reloads on PDF changes; press R there if your setup does not.".to_string(),
            String::new(),
        ];
        for (index, section) in sections.iter().enumerate() {
            lines.push(section.title.to_string());
            for (key, description) in section.hints {
                lines.push(format!("  {key:<14} {description}"));
            }
            if index + 1 < sections.len() {
                lines.push(String::new());
            }
        }

        Overlay {
            title: "Keybindings".to_string(),
            lines,
            edit_path: None,
            is_error: false,
            offset: 0,
            scroll: gpui::ScrollHandle::new(),
        }
    }
}
