// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 编辑器主题：内嵌的 VS Code Dark+ 及其 `dark_vs.json` 基础色。
//!
//! 主题 JSON 来自 VS Code，随模块打包；授权见 `themes/LICENSE-vscode.txt`。

use std::sync::Arc;

use gpui_monaco::Theme;

const DARK_PLUS: &str = include_str!("themes/dark_plus.json");
const DARK_VS: &str = include_str!("themes/dark_vs.json");

/// 编辑器主题显示名，显示在状态栏右侧。
pub const NAME: &str = "Dark+";

/// 加载内置 Dark+ 主题。
///
/// 编译器把 JSON 内嵌进二进制，解析失败只可能是打包错误，因此直接 panic。
pub fn dark_plus() -> Arc<Theme> {
    let theme = Theme::from_vscode_json_with_includes(DARK_PLUS, &|include| {
        (include.trim_start_matches("./") == "dark_vs.json").then(|| DARK_VS.to_string())
    })
    .expect("Dark+ 主题解析失败");
    Arc::new(theme)
}
