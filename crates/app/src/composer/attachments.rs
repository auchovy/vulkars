// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 附件条：把附件模型投影成视图数据并接线移除动作。
//!
//! 视觉组件位于 [`ui::composer::attachments`]，这里保留大小格式化与模型投影。

use gpui::{App, ClickEvent, Div, Stateful, Window};

use ui::composer::attachments::{
    AttachmentStatus, AttachmentType, AttachmentView,
};
use ui::theme::Theme;

use super::model::{Attachment, AttachmentKind, UploadState};

/// 渲染附件条；`on_remove` 收到被点击移除的附件 id。
pub fn render(
    theme: &Theme,
    attachments: &[Attachment],
    on_remove: impl Fn(u64, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let sizes = attachments
        .iter()
        .map(|attachment| match attachment.upload {
            UploadState::Ready => Some(format_size(attachment.size)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let views = attachments
        .iter()
        .zip(sizes.iter())
        .map(|(attachment, size)| AttachmentView {
            id: attachment.id,
            name: attachment.name.as_str(),
            kind: match attachment.kind {
                AttachmentKind::Image => AttachmentType::Image,
                AttachmentKind::Document => AttachmentType::Document,
                AttachmentKind::File => AttachmentType::File,
            },
            status: match attachment.upload {
                UploadState::Ready => {
                    AttachmentStatus::Ready(size.as_deref().unwrap_or_default())
                }
                UploadState::Failed => AttachmentStatus::Failed,
                UploadState::Uploading(percent) => {
                    AttachmentStatus::Uploading(percent)
                }
            },
        })
        .collect::<Vec<_>>();
    ui::composer::attachments::render(theme, &views, on_remove)
}

fn format_size(size: u64) -> String {
    const KB: f64 = 1024.;
    const MB: f64 = KB * 1024.;
    let bytes = size as f64;
    if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes / KB)
    } else {
        format!("{size} B")
    }
}
