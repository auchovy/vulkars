// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 外观设置分页（对应 `packages/app/src/settings/appearance/appearance.tsx`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::model::ReduceMotion;
use crate::settings::screen::ColorScheme;
use crate::settings::Screen;

use super::{
    action_button, chip, controls_row, note, page_body, page_header, row, section, segmented,
};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let appearance = screen.settings().appearance.clone();

    let color_scheme = row(theme, "配色方案", "选择浅色、深色，或跟随系统外观。").child(segmented(
        theme,
        "settings-color-scheme",
        screen.color_scheme,
        &[
            (ColorScheme::Light, "浅色"),
            (ColorScheme::Dark, "深色"),
            (ColorScheme::System, "跟随系统"),
        ],
        |screen, value| screen.color_scheme = value,
        cx,
    ));

    let ui_font = font_row(
        theme,
        "界面字体",
        "选择整个界面使用的字体",
        &appearance.sans,
        0,
        |screen| screen.edit_settings(|s| s.appearance.sans.clear()),
        cx,
    );
    let code_font = font_row(
        theme,
        "代码字体",
        "选择代码块、行内代码与工具输出使用的字体",
        &appearance.mono,
        1,
        |screen| screen.edit_settings(|s| s.appearance.mono.clear()),
        cx,
    );
    let terminal_font = font_row(
        theme,
        "终端字体",
        "选择终端使用的字体",
        &appearance.terminal,
        2,
        |screen| screen.edit_settings(|s| s.appearance.terminal.clear()),
        cx,
    );

    let font_size = row(theme, "正文字号", "调整对话正文的文字大小").child(segmented(
        theme,
        "settings-font-size",
        appearance.font_size,
        &[(12.0, "12"), (13.0, "13"), (14.0, "14"), (16.0, "16")],
        |screen, value| screen.edit_settings(|s| s.appearance.font_size = value),
        cx,
    ));

    let zoom = row(theme, "缩放", "放大应用中的文字和控件").child(segmented(
        theme,
        "settings-zoom",
        screen.zoom_percent,
        &[
            (90.0, "90%"),
            (100.0, "100%"),
            (110.0, "110%"),
            (125.0, "125%"),
        ],
        |screen, value| screen.zoom_percent = value,
        cx,
    ));

    let reduce_motion = row(theme, "减少动态效果", "减少动画，或跟随系统设置").child(segmented(
        theme,
        "settings-reduce-motion",
        appearance.reduce_motion,
        &[
            (ReduceMotion::System, "跟随系统"),
            (ReduceMotion::Always, "总是减少"),
            (ReduceMotion::Never, "不减少"),
        ],
        |screen, value| screen.edit_settings(|s| s.appearance.reduce_motion = value),
        cx,
    ));

    page_body(vec![
        page_header(theme, "外观", "自定义主题和字体").into_any_element(),
        section(
            theme,
            Some("主题"),
            vec![color_scheme.into_any_element()],
        )
        .into_any_element(),
        section(
            theme,
            Some("字体"),
            vec![
                ui_font.into_any_element(),
                code_font.into_any_element(),
                terminal_font.into_any_element(),
            ],
        )
        .into_any_element(),
        note(
            theme,
            "留空时使用默认字体；保存前会按 normalize_font_family 清理非法字符。",
        )
        .into_any_element(),
        section(
            theme,
            Some("显示"),
            vec![
                font_size.into_any_element(),
                zoom.into_any_element(),
                reduce_motion.into_any_element(),
            ],
        )
        .into_any_element(),
    ])
    .into_any_element()
}

fn font_row(
    theme: &Theme,
    title: &'static str,
    description: &'static str,
    value: &str,
    index: usize,
    clear: impl Fn(&mut Screen) + 'static,
    cx: &mut Context<Screen>,
) -> gpui::Div {
    let label = if value.trim().is_empty() {
        "默认字体".to_string()
    } else {
        value.to_string()
    };
    let mut controls = controls_row().child(chip(theme, label));
    if !value.trim().is_empty() {
        controls = controls.child(action_button(
            theme,
            ("settings-font-reset", index),
            "恢复默认",
            clear,
            cx,
        ));
    }
    row(theme, title, description).child(controls)
}
