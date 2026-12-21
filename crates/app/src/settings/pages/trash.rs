// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回收站设置分页（对应 `packages/app/src/settings/trash/trash.tsx`）。

use gpui::{AnyElement, Context, IntoElement};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{empty_state, note, page_body, page_header};

pub(crate) fn render(_screen: &Screen, theme: &Theme, _cx: &mut Context<Screen>) -> AnyElement {
    page_body(vec![
        page_header(
            theme,
            "回收站",
            "移到回收站的会话和项目保留 7 天，之后自动永久删除；磁盘上的文件夹不会被删除。",
        )
        .into_any_element(),
        empty_state(
            theme,
            "回收站是空的",
            "删除的会话和项目会在这里保留 7 天，之后永久删除。",
        )
        .into_any_element(),
        note(
            theme,
            "回收站只移除索引；磁盘上的项目文件夹仍需手动清理。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}
