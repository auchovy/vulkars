// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 侧栏开合的弹簧动画状态。
//!
//! 标题栏左段与侧栏面板共享同一个动画宽度，折叠时两者作为同一块面板收缩。

use std::time::Instant;

use gpui::{SpringConfig, SpringState};

/// 略高于临界阻尼，宽度单调收敛、不会过冲。
const SPRING: SpringConfig = SpringConfig::new(320., 36., 1.);
const EPSILON: f32 = 0.25;

/// 侧栏宽度弹簧：调用方每帧推进一次，得到当前宽度与是否仍在动画中。
pub struct SidebarMotion {
    state: SpringState,
    target: f32,
    updated_at: Instant,
}

impl SidebarMotion {
    pub fn new(width: f32) -> Self {
        Self {
            state: SpringState {
                position: width,
                velocity: 0.,
            },
            target: width,
            updated_at: Instant::now(),
        }
    }

    /// 推进到 `now`；拖动宽度或减少动态效果时直接吸附到目标宽度。
    pub fn step(&mut self, target: f32, snap: bool, now: Instant) -> (f32, bool) {
        // 目标改变的那一帧不推进：静止期间窗口没有重绘，若按上次时间推进，
        // 弹簧会一步跳到终点而看不到动画。
        let elapsed = if target == self.target {
            now.saturating_duration_since(self.updated_at).as_secs_f32()
        } else {
            0.
        };
        self.target = target;
        self.updated_at = now;
        if snap {
            self.state = SpringState {
                position: target,
                velocity: 0.,
            };
            return (target, false);
        }
        self.state = SPRING.step(self.state, target, elapsed);
        if SPRING.is_settled(self.state, target, EPSILON) {
            self.state = SpringState {
                position: target,
                velocity: 0.,
            };
            (target, false)
        } else {
            (self.state.position, true)
        }
    }
}
