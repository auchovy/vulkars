// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

/// 分段控件的指针拖动状态；由调用方保存，并在后续渲染中传回
/// [`segmented`](super::view::segmented)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegmentedDrag {
    /// 按下时指针相对滑块左缘的横向偏移。
    pub(super) grab: f32,
    /// 按下时的窗口横坐标，用于区分点击与拖动。
    pub(super) press_x: f32,
    /// 按下位置对应的选项索引；未拖动的点击提交这一项。
    pub(super) press_index: usize,
    /// 轨道左缘的窗口横坐标。
    pub(super) track_x: f32,
    /// 拖动中的滑块连续位置，单位为选项索引；`None` 表示尚未进入拖动。
    pub(super) position: Option<f32>,
}

/// 分段控件的指针交互事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegmentedEvent {
    /// 按下或拖动中，滑块状态更新。
    Drag(SegmentedDrag),
    /// 提交选中项并结束本次交互。
    Commit(usize),
    /// 丢弃本次按压；窗口失去按下状态时由控件发起，不改变选中项。
    Cancel,
}
