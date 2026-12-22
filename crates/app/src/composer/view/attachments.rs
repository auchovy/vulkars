// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区附件条视觉组件：文件 chip、图片与文档占位、移除按钮和上传进度。

use gpui::{App, ClickEvent, Div, Rgba, SharedString, Stateful, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 附件类型，决定左侧图标的字形与颜色。
#[derive(Clone, Copy)]
pub enum AttachmentType {
    Image,
    Document,
    File,
}

/// 附件上传状态；`Ready` 携带已格式化的文件大小。
pub enum AttachmentStatus<'a> {
    Ready(&'a str),
    Failed,
    Uploading(u8),
}

/// 一条附件的视图数据。
pub struct AttachmentView<'a> {
    pub id: u64,
    pub name: &'a str,
    pub kind: AttachmentType,
    pub status: AttachmentStatus<'a>,
}

/// 渲染附件条；`on_remove` 收到被点击移除的附件 id。
pub fn render(
    theme: &Theme,
    attachments: &[AttachmentView<'_>],
    on_remove: impl Fn(u64, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    super::chip::strip("composer-attachments").children(attachments.iter().map(|attachment| {
        let handler = on_remove.clone();
        let id = attachment.id;
        chip(theme, attachment, move |event, window, cx| {
            handler(id, event, window, cx)
        })
    }))
}

fn chip(
    theme: &Theme,
    attachment: &AttachmentView<'_>,
    on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let id = attachment.id;
    super::chip::surface(theme, format!("composer-attachment-{id}"))
        .child(kind_badge(theme, &attachment.kind))
        .child(
            div()
                .max_w(px(150.))
                .truncate()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.text_base)
                .child(attachment.name.to_owned()),
        )
        .child(detail(theme, &attachment.status))
        .child(super::chip::remove_button(
            theme,
            format!("composer-attachment-remove-{id}"),
            on_remove,
        ))
}

fn kind_badge(theme: &Theme, kind: &AttachmentType) -> Div {
    let (glyph, color) = match kind {
        AttachmentType::Image => ("◫", theme.colors.accent),
        AttachmentType::Document => ("▤", theme.colors.text_secondary),
        AttachmentType::File => ("▧", theme.colors.text_secondary),
    };
    div()
        .size(px(22.))
        .flex_shrink_0()
        .rounded_md()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.raised_bg)
        .text_size(ui_rem(12.))
        .line_height(ui_rem(16.))
        .text_color(color)
        .child(glyph)
}

fn detail(theme: &Theme, status: &AttachmentStatus<'_>) -> Div {
    match status {
        AttachmentStatus::Ready(label) => small_text(label.to_owned(), theme.colors.text_muted),
        AttachmentStatus::Failed => small_text("上传失败".to_owned(), theme.colors.text_secondary),
        AttachmentStatus::Uploading(percent) => div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .w(px(44.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(theme.colors.hairline)
                    .child(
                        div()
                            .w(px(44. * f32::from(*percent) / 100.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(theme.colors.accent),
                    ),
            )
            .child(small_text(format!("{percent}%"), theme.colors.accent)),
    }
}

fn small_text(text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .flex_shrink_0()
        .text_size(ui_rem(11.))
        .line_height(ui_rem(16.))
        .text_color(color)
        .child(text.into())
}
