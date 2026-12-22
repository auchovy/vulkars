// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

/// 离散滑块的拖动状态；由调用方保存，并在后续渲染中传回
/// [`slider`](super::view::slider)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderDrag {
    /// 指针在轨道上的连续比例 0..=1；`Some` 表示正在按住拖动。
    pub(super) position: Option<f32>,
}

/// 离散滑块的指针交互事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderEvent {
    /// 按下或拖动中：`index` 为离指针最近的档位，`drag` 为最新拖动状态。
    Drag { drag: SliderDrag, index: usize },
    /// 点击或松手：提交最近的档位并结束拖动。
    Commit(usize),
    /// 丢弃本次按压；窗口失去按下状态时由控件发起。
    Cancel,
}
