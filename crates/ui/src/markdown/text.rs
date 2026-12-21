// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 解析阶段共用的文本辅助函数。

pub(super) fn leading_spaces(line: &str) -> usize {
    line.chars().take_while(|&c| c == ' ').count()
}

pub(super) fn strip_indent<'a>(line: &'a str, count: usize) -> &'a str {
    let mut removed = 0;
    let mut byte = 0;
    for ch in line.chars() {
        if removed >= count || ch != ' ' {
            break;
        }
        removed += 1;
        byte += 1;
    }
    &line[byte..]
}

pub(super) fn strip_leading_spaces(line: &str) -> &str {
    let count = leading_spaces(line).min(3);
    &line[count..]
}

/// 判断行尾是否是两个以上空格或奇数个反斜杠，返回去尾后的文本。
pub(super) fn split_hard_break(line: &str) -> (&str, bool) {
    let trimmed = line.trim_end_matches([' ', '\t']);
    let trailing = &line[trimmed.len()..];
    if trailing.chars().filter(|&c| c == ' ').count() >= 2 {
        return (trimmed, true);
    }
    let backslashes = trimmed.chars().rev().take_while(|&c| c == '\\').count();
    if backslashes % 2 == 1 {
        return (&trimmed[..trimmed.len() - 1], true);
    }
    (trimmed, false)
}
