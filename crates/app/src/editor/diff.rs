// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! git diff 行标记：用 `gpui_monaco::diff` 计算基线到当前文档的变化，
//! 生成整行装饰与按行统计。
//!
//! 颜色取自 `ui::theme::editor` 的 diff token：新增绿、删除红、修改蓝。

use std::ops::Range;

use gpui::{rgb, rgba};
use gpui_monaco::diff::{DetailedLineRangeMapping, DiffOptions, compute_diff};
use gpui_monaco::text::{PointUtf16, normalize_line_endings};
use gpui_monaco::{
    DecorationColor, DecorationOptions, OverviewRulerDecoration, OverviewRulerLane, TextModel,
};
use ui::theme::editor as tokens;

/// 按行统计的 diff 变化量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffSummary {
    /// 新增行数。
    pub added: usize,
    /// 删除行数。
    pub removed: usize,
    /// 修改行数。
    pub modified: usize,
}

#[derive(Clone, Copy)]
enum ChangeKind {
    Added,
    Removed,
    Modified,
}

fn line_options(kind: ChangeKind) -> DecorationOptions {
    let (glyph, color, background, overview, tooltip) = match kind {
        ChangeKind::Added => (
            "+",
            tokens::DIFF_ADDED,
            tokens::DIFF_ADDED_BG,
            tokens::DIFF_ADDED_OVERVIEW,
            "git: 新增的行",
        ),
        ChangeKind::Removed => (
            "-",
            tokens::DIFF_REMOVED,
            tokens::DIFF_REMOVED_BG,
            tokens::DIFF_REMOVED_OVERVIEW,
            "git: 删除的行",
        ),
        ChangeKind::Modified => (
            "~",
            tokens::DIFF_MODIFIED,
            tokens::DIFF_MODIFIED_BG,
            tokens::DIFF_MODIFIED_OVERVIEW,
            "git: 修改的行",
        ),
    };
    DecorationOptions {
        background: Some(rgba(background).into()),
        is_whole_line: true,
        gutter_bar: Some(rgb(color).into()),
        lines_decoration_text: Some((glyph.into(), rgb(color).into())),
        lines_decorations_tooltip: Some(tooltip.into()),
        overview_ruler: Some(OverviewRulerDecoration::new(
            DecorationColor::from(rgba(overview)),
            OverviewRulerLane::Right,
        )),
        ..Default::default()
    }
}

/// 把 0 起始、右端不包含的行号区间映射为覆盖整行的 UTF-16 范围。
fn rows_range(model: &TextModel, rows: Range<u32>) -> Range<PointUtf16> {
    debug_assert!(rows.start < rows.end, "装饰范围至少包含一行");
    let last = model.line_count().saturating_sub(1);
    let start = rows.start.min(last);
    let end = rows.end.saturating_sub(1).min(last);
    PointUtf16::new(start, 0)..PointUtf16::new(end, model.line_len_utf16(end))
}

/// 基线文本按 TextModel 的规则切行：去掉可选 BOM，把换行归一化为 `\n`，
/// 末尾换行保留一个空行，保证行号与模型一致。
fn base_lines(base: &str) -> Vec<String> {
    let base = base.strip_prefix('\u{feff}').unwrap_or(base);
    let base = normalize_line_endings(base);
    base.split('\n').map(str::to_owned).collect()
}

fn build_decorations(
    model: &TextModel,
    changes: &[DetailedLineRangeMapping],
) -> (Vec<(Range<PointUtf16>, DecorationOptions)>, DiffSummary) {
    let mut decorations = Vec::new();
    let mut summary = DiffSummary::default();
    for change in changes {
        match (change.original.is_empty(), change.modified.is_empty()) {
            (true, false) => {
                summary.added += change.modified.len();
                decorations.push((
                    rows_range(model, change.modified.to_rows()),
                    line_options(ChangeKind::Added),
                ));
            }
            (false, true) => {
                summary.removed += change.original.len();
                let last = model.line_count().saturating_sub(1) as usize;
                let row = change
                    .modified
                    .start_line_number
                    .saturating_sub(1)
                    .min(last) as u32;
                decorations.push((
                    rows_range(model, row..row + 1),
                    line_options(ChangeKind::Removed),
                ));
            }
            (false, false) => {
                summary.modified += change.modified.len();
                decorations.push((
                    rows_range(model, change.modified.to_rows()),
                    line_options(ChangeKind::Modified),
                ));
            }
            (true, true) => {}
        }
    }
    (decorations, summary)
}

/// 以 `base` 为基线、模型当前内容为修改结果，生成整行装饰与统计。
///
/// 只应在打开文档或刷新基线时调用；逐次击键重算全文 diff 会卡住大文件。
pub fn decorations(
    model: &TextModel,
    base: &str,
) -> (Vec<(Range<PointUtf16>, DecorationOptions)>, DiffSummary) {
    let current = model.lines_content();
    let original = base_lines(base);
    let diff = compute_diff(&original, &current, &DiffOptions::default());
    build_decorations(model, &diff.changes)
}
