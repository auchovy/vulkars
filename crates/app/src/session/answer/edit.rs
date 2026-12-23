// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 编辑类工具的文件内容与 +/- diff 卡片。
//!
//! `edit` 展示被替换的旧行与新行，`write` 展示写入后的整份内容，`patch`
//! 展示补丁里带前缀的行；输入无法识别时由调用方回退到普通 IO 卡片。

use gpui::{AnyElement, Div, div, prelude::*, px};
use serde_json::{Map, Value};
use timeline::message::ToolPart;
use timeline::tool::{self, ToolInput};
use ui::icons::Icon;
use ui::widgets::hairline;

use super::Ctx;
use super::pre_text;
use super::scroll::capped_scroll;

/// diff 中一行的类别。
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Added,
    Removed,
    Context,
}

struct DiffLine {
    kind: LineKind,
    text: String,
}

struct FileDiff {
    path: Option<String>,
    lines: Vec<DiffLine>,
}

/// 编辑类工具展开后的卡片；输入里找不到文件或改动时返回 `None`。
pub(crate) fn edit_card(
    ctx: &Ctx,
    key: &str,
    tool: &ToolPart,
    failed: bool,
) -> Option<AnyElement> {
    let diff = parse_diff(tool)?;
    let error = failed
        .then(|| tool::tool_error(tool))
        .flatten()
        .filter(|error| !error.is_empty());
    if diff.path.is_none() && diff.lines.is_empty() && error.is_none() {
        return None;
    }
    Some(card(ctx, key, &diff, error.as_deref()))
}

fn parse_diff(tool: &ToolPart) -> Option<FileDiff> {
    match tool.state.input_view() {
        ToolInput::Object(input) => parse_fields(input),
        ToolInput::Text(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(input)) => parse_fields(&input),
            _ if is_patch_tool(&tool.name) => Some(patch_diff(None, raw)),
            _ => None,
        },
    }
}

fn is_patch_tool(name: &str) -> bool {
    matches!(name, "patch" | "apply_patch")
}

fn text_field<'a>(
    input: &'a Map<String, Value>,
    keys: &[&str],
) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
}

fn parse_fields(input: &Map<String, Value>) -> Option<FileDiff> {
    let path = text_field(input, &["path", "filePath"])
        .filter(|path| !path.is_empty())
        .map(str::to_string);
    if let Some(old) = text_field(input, &["old_string", "oldString"]) {
        let new = text_field(input, &["new_string", "newString"]).unwrap_or("");
        return Some(FileDiff {
            path,
            lines: replace_lines(old, new),
        });
    }
    if let Some(content) = text_field(input, &["content"]) {
        return Some(FileDiff {
            path,
            lines: added_lines(content),
        });
    }
    if let Some(patch) = text_field(input, &["patch", "diff", "input"]) {
        return Some(patch_diff(path, patch));
    }
    path.map(|path| FileDiff {
        path: Some(path),
        lines: Vec::new(),
    })
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    body.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

fn diff_line(kind: LineKind, text: &str) -> DiffLine {
    DiffLine {
        kind,
        text: text.to_string(),
    }
}

fn added_lines(content: &str) -> Vec<DiffLine> {
    split_lines(content)
        .into_iter()
        .map(|text| diff_line(LineKind::Added, text))
        .collect()
}

/// 同一段文本的首尾公共行保留为上下文，中间旧行标删除、新行标新增。
fn replace_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let old = split_lines(old);
    let new = split_lines(new);
    let prefix = old
        .iter()
        .zip(new.iter())
        .take_while(|(left, right)| left == right)
        .count();
    let max_suffix = old.len().min(new.len()) - prefix;
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take(max_suffix)
        .take_while(|(left, right)| left == right)
        .count();
    let old_mid = &old[prefix..old.len() - suffix];
    let new_mid = &new[prefix..new.len() - suffix];
    let mut lines = Vec::with_capacity(prefix + old_mid.len() + new_mid.len() + suffix);
    lines.extend(
        old[..prefix]
            .iter()
            .map(|text| diff_line(LineKind::Context, text)),
    );
    lines.extend(
        old_mid
            .iter()
            .map(|text| diff_line(LineKind::Removed, text)),
    );
    lines.extend(new_mid.iter().map(|text| diff_line(LineKind::Added, text)));
    lines.extend(
        old[old.len() - suffix..]
            .iter()
            .map(|text| diff_line(LineKind::Context, text)),
    );
    lines
}

/// 解析补丁文本里带 `+`/`-`/空格前缀的行；文件头与 hunk 头跳过。
fn patch_diff(path: Option<String>, patch: &str) -> FileDiff {
    let mut file = path;
    let mut lines = Vec::new();
    for raw in patch.lines() {
        if let Some(rest) = raw.strip_prefix("+++ ") {
            if file.is_none() {
                let name = rest.strip_prefix("b/").unwrap_or(rest).trim();
                if !name.is_empty() && name != "/dev/null" {
                    file = Some(name.to_string());
                }
            }
            continue;
        }
        if is_patch_header(raw) {
            continue;
        }
        let (kind, text) = match raw.chars().next() {
            Some('+') => (LineKind::Added, &raw[1..]),
            Some('-') => (LineKind::Removed, &raw[1..]),
            Some(' ') => (LineKind::Context, &raw[1..]),
            _ => continue,
        };
        lines.push(diff_line(kind, text));
    }
    FileDiff { path: file, lines }
}

fn is_patch_header(line: &str) -> bool {
    line.starts_with("--- ")
        || line.starts_with("@@")
        || line.starts_with("diff ")
        || line.starts_with("index ")
}

fn card(
    ctx: &Ctx,
    key: &str,
    diff: &FileDiff,
    error: Option<&str>,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let mut body = div().flex().flex_col().gap(px(8.)).min_w(px(0.));
    let header = header(ctx, diff);
    let has_header = header.is_some();
    if let Some(header) = header {
        body = body.child(header);
    }
    if !diff.lines.is_empty() {
        if has_header {
            body = body.child(hairline(colors.border_muted));
        }
        let rows = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w(px(0.))
            .children(diff.lines.iter().map(|line| render_line(ctx, line)));
        body = body.child(capped_scroll(
            ctx,
            &format!("edit-diff:{key}"),
            260.0,
            16.0,
            colors.answer_surface,
            rows,
        ));
    }
    if let Some(error) = error {
        if has_header || !diff.lines.is_empty() {
            body = body.child(hairline(colors.border_muted));
        }
        body = body.child(pre_text(ctx.theme, error, colors.danger));
    }
    div()
        .mt(px(4.))
        .pl(px(30.))
        .min_w(px(0.))
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border_muted)
        .bg(colors.answer_surface)
        .px(px(22.))
        .pt(px(10.))
        .pb(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(body)
        .into_any_element()
}

fn header(ctx: &Ctx, diff: &FileDiff) -> Option<Div> {
    let colors = ctx.theme.colors;
    let stats = stats(ctx, diff);
    if diff.path.is_none() && stats.is_none() {
        return None;
    }
    let mut row = div().flex().items_center().gap(px(6.)).min_w(px(0.));
    if let Some(path) = &diff.path {
        row = row
            .child(Icon::FileDocument.view(
                ctx.theme.typography.body_size(14.),
                colors.answer_ink_tertiary,
            ))
            .child(
                div()
                    .min_w(px(0.))
                    .flex_1()
                    .truncate()
                    .text_size(px(ctx.theme.typography.body_size(12.)))
                    .line_height(px(ctx.theme.typography.body_size(20.)))
                    .text_color(colors.answer_ink_secondary)
                    .child(path.clone()),
            );
    }
    if let Some(stats) = stats {
        row = row.child(stats);
    }
    Some(row)
}

fn stats(ctx: &Ctx, diff: &FileDiff) -> Option<Div> {
    let additions = diff
        .lines
        .iter()
        .filter(|line| line.kind == LineKind::Added)
        .count();
    let deletions = diff
        .lines
        .iter()
        .filter(|line| line.kind == LineKind::Removed)
        .count();
    if additions == 0 && deletions == 0 {
        return None;
    }
    let colors = ctx.theme.colors;
    let mut row = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.))
        .text_size(px(ctx.theme.typography.body_size(11.)))
        .line_height(px(ctx.theme.typography.body_size(18.)));
    if additions > 0 {
        row = row.child(
            div()
                .text_color(colors.success)
                .child(format!("+{additions}")),
        );
    }
    if deletions > 0 {
        row = row.child(
            div()
                .text_color(colors.danger)
                .child(format!("-{deletions}")),
        );
    }
    Some(row)
}

fn render_line(ctx: &Ctx, line: &DiffLine) -> Div {
    let colors = ctx.theme.colors;
    let (mark, color) = match line.kind {
        LineKind::Added => ("+", colors.success),
        LineKind::Removed => ("-", colors.danger),
        LineKind::Context => (" ", colors.answer_ink_secondary),
    };
    let text = if line.text.is_empty() {
        " "
    } else {
        line.text.as_str()
    };
    div()
        .flex()
        .w_full()
        .min_w(px(0.))
        .font(ctx.theme.typography.mono_font())
        .text_size(px(ctx.theme.typography.body_size(11.)))
        .line_height(px(ctx.theme.typography.body_size(20.)))
        .text_color(color)
        .child(div().flex_shrink_0().w(px(10.)).child(mark))
        .child(div().min_w(px(0.)).flex_1().child(text.to_string()))
}
