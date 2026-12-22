// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Toast 队列模型。

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToastVariant {
    #[default]
    Info,
    Success,
    Error,
    Warning,
    Loading,
}

impl ToastVariant {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Loading => "loading",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToastActionVariant {
    #[default]
    Primary,
    Secondary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction {
    pub label: String,
    pub variant: ToastActionVariant,
    /// 点击后关闭 toast。
    pub dismiss_on_click: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ToastOptions {
    pub title: Option<String>,
    pub description: Option<String>,
    pub variant: ToastVariant,
    pub duration_ms: Option<u64>,
    pub persistent: bool,
    pub actions: Vec<ToastAction>,
}

impl ToastOptions {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            ..Default::default()
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_variant(mut self, variant: ToastVariant) -> Self {
        self.variant = variant;
        self
    }

    fn same_presentation(&self, other: &ToastOptions) -> bool {
        self.title == other.title
            && self.description == other.description
            && self.variant == other.variant
            && self.duration_ms == other.duration_ms
            && self.persistent == other.persistent
            && self.actions.len() == other.actions.len()
            && self
                .actions
                .iter()
                .zip(&other.actions)
                .all(|(first, second)| {
                    first.label == second.label
                        && first.variant == second.variant
                        && first.dismiss_on_click == second.dismiss_on_click
                })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub options: ToastOptions,
    /// 重复展示同一 toast 时递增，供界面做脉冲提示。
    pub pulses: u64,
}

/// 对应 `showToast` 的去重与队列规则：同一表现的 toast 若在队尾则
/// 原地更新并脉冲；若不在队尾则移除旧条目后重新追加。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ToastQueue {
    toasts: Vec<Toast>,
    next_id: u64,
}

impl ToastQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn len(&self) -> usize {
        self.toasts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    pub fn show(&mut self, options: ToastOptions) -> u64 {
        let active = self
            .toasts
            .iter()
            .position(|toast| toast.options.same_presentation(&options));
        if let Some(index) = active {
            if index + 1 == self.toasts.len() {
                let toast = &mut self.toasts[index];
                toast.options = options;
                toast.pulses += 1;
                return toast.id;
            }
            self.toasts.remove(index);
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.toasts.push(Toast {
            id,
            options,
            pulses: 0,
        });
        id
    }

    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.toasts.len();
        self.toasts.retain(|toast| toast.id != id);
        before != self.toasts.len()
    }

    pub fn dismiss_all(&mut self) {
        self.toasts.clear();
    }
}
