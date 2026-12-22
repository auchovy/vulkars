// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gpui::{Animation, AnimationExt, Div, IntoElement, Rgba, div, prelude::*, px};

use theme::Theme;

/// spinner 动画使用唯一 ElementId，避免多个加载指示器共享动画状态。
static SPINNER_ID: AtomicUsize = AtomicUsize::new(0);

/// 加载指示器：20×20 的 8 点环形旋转，周期 900ms 无限循环（loader.css），
/// 颜色取 --v2-icon-icon-muted（text_muted），透明度沿旋转方向衰减。
pub fn spinner(theme: &Theme) -> impl IntoElement {
    let color = theme.colors.text_muted;
    let id = ("spinner", SPINNER_ID.fetch_add(1, Ordering::Relaxed));
    let animation = Animation::new(Duration::from_millis(900)).repeat_synced();
    spinner_dots(color, 0.0)
        .with_animation(id, animation, move |_, delta| spinner_dots(color, delta))
}

fn spinner_dots(color: Rgba, phase: f32) -> Div {
    (0..8).fold(div().relative().size(px(20.)), |ring, i| {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        // 圆点沿半径 7.5px 的圆环排布，圆心 (10, 10)，点径 2px。
        let x = 10.0 + 7.5 * angle.cos() - 1.0;
        let y = 10.0 + 7.5 * angle.sin() - 1.0;
        let distance = (phase * 8.0 - i as f32).rem_euclid(8.0) / 8.0;
        ring.child(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .size(px(2.))
                .rounded(px(999.))
                .bg(color)
                .opacity(0.15 + 0.85 * (1.0 - distance)),
        )
    })
}
