//! A compact dark palette inspired by the TUI's Tokyo Night colours.

use gpui::{Div, SharedString, div, prelude::*, px, rgb};

pub const BG: u32 = 0x16161e;
pub const PANEL: u32 = 0x1f2335;
pub const PANEL_ALT: u32 = 0x24283b;
pub const TITLE_BG: u32 = 0x1b1e2e;
pub const BORDER: u32 = 0x2f3549;
pub const BORDER_FOCUS: u32 = 0x7aa2f7;
pub const ACCENT: u32 = 0x7aa2f7;
pub const GREEN: u32 = 0x9ece6a;
pub const YELLOW: u32 = 0xe0af68;
pub const RED: u32 = 0xf7768e;
pub const MAGENTA: u32 = 0xbb9af7;
pub const CYAN: u32 = 0x7dcfff;
pub const DIM: u32 = 0x565f89;
pub const FAINT: u32 = 0x414868;
pub const TEXT: u32 = 0xc0caf5;
pub const SELECTED_BG: u32 = 0x283457;
pub const HOVER_BG: u32 = 0x23283d;
pub const SELECTED_TEXT: u32 = 0xdbe7ff;
pub const CHIP_TEXT: u32 = 0x11121a;

pub fn chip(text: impl Into<SharedString>, background: u32, foreground: u32) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(20.))
        .px(px(7.))
        .rounded_full()
        .bg(rgb(background))
        .text_color(rgb(foreground))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text.into())
}

pub fn keycap(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(18.))
        .px(px(5.))
        .rounded(px(4.))
        .bg(rgb(0x2a2f45))
        .text_color(rgb(TEXT))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(text.into())
}

pub fn dim_chip(text: impl Into<SharedString>) -> Div {
    chip(text, 0x2a2f45, DIM)
}

pub fn section_title(text: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(CYAN))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::BOLD)
        .child(text.into())
}

pub fn subtle_rule() -> Div {
    div().h(px(1.)).w_full().bg(rgb(BORDER))
}
