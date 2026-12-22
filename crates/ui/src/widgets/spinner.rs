// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Orbital Capture 加载指示器。
//!
//! 对应 vulkara `packages/ui/src/components/spinner`：16 单位坐标系，
//! `loading` 显示三个呼吸光点，`working` 收缩为原子核与两条倾斜轨道。
//! 所有动画共用同一时间基准，状态切换按 CSS transition 的时长与缓动过渡。

use std::f32::consts::TAU;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, LineCap,
    LineJoin, PathBuilder, PathStyle, Pixels, Rgba, StrokeOptions, Style, Window, point, px,
};

const CENTER: (f32, f32) = (8.0, 8.0);
const SIZE: f32 = 18.0;
const ELLIPSE_RX: f32 = 6.2;
const ELLIPSE_RY: f32 = 2.3;
const TAIL_SQUASH: f32 = 0.37097;
/// 竖直压扁后描边宽度的几何平均缩放：sqrt(0.37097)。
const TAIL_STROKE_SCALE: f32 = 0.60907;
const CORE_DIAMETER: f32 = 3.7;
const ELECTRON_DIAMETER: f32 = 2.7;

/// spinner 的两种形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerState {
    /// 等待输出：三个呼吸光点。
    Loading,
    /// 处理中：原子核与两条倾斜轨道。
    Working,
}

/// 18×18 的 Orbital Capture 指示器，`id` 需在同一作用域内稳定且唯一。
pub fn spinner(color: Rgba, state: SpinnerState, id: impl Into<ElementId>) -> Spinner {
    Spinner {
        id: id.into(),
        color,
        state,
        size: px(SIZE),
    }
}

pub struct Spinner {
    id: ElementId,
    color: Rgba,
    state: SpinnerState,
    size: Pixels,
}

impl Spinner {
    /// 覆盖默认的 18×18 尺寸，内部图形随边界等比缩放。
    pub fn with_size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
}

struct SpinnerClock {
    state: SpinnerState,
    changed_at: Instant,
}

impl Element for Spinner {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = self.size.into();
        style.size.height = self.size.into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let state = self.state;
        let dt = match id {
            Some(global_id) => {
                window.with_element_state(global_id, |previous: Option<SpinnerClock>, _window| {
                    let mut clock = previous.unwrap_or(SpinnerClock {
                        state,
                        changed_at: now - Duration::from_secs(2),
                    });
                    if clock.state != state {
                        clock.state = state;
                        clock.changed_at = now;
                    }
                    let dt = if now > clock.changed_at {
                        (now - clock.changed_at).as_secs_f32()
                    } else {
                        0.0
                    };
                    (dt, clock)
                })
            }
            None => 0.0,
        };
        let elapsed = if reduce_motion {
            0.0
        } else {
            animation_elapsed(now)
        };
        paint_scene(
            window,
            bounds,
            self.color,
            state,
            dt,
            elapsed,
            reduce_motion,
        );
        if !reduce_motion {
            window.request_animation_frame();
        }
    }
}

fn animation_elapsed(now: Instant) -> f32 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let epoch = EPOCH.get_or_init(|| now);
    if now > *epoch {
        (now - *epoch).as_secs_f32()
    } else {
        0.0
    }
}

#[derive(Clone, Copy)]
enum Orbit {
    A,
    B,
}

impl Orbit {
    fn base_angle(self) -> f32 {
        match self {
            Orbit::A => 24.0,
            Orbit::B => 144.0,
        }
    }

    fn loading_tx(self) -> f32 {
        match self {
            Orbit::A => -4.4,
            Orbit::B => 4.4,
        }
    }

    fn working_tilt(self) -> f32 {
        match self {
            Orbit::A => -45.0,
            Orbit::B => 45.0,
        }
    }

    fn tail_delay(self) -> f32 {
        match self {
            Orbit::A => 0.0,
            Orbit::B => 0.52,
        }
    }

    fn tail(self) -> &'static [TailArc; 3] {
        match self {
            Orbit::A => &TAIL_CW,
            Orbit::B => &TAIL_CCW,
        }
    }

    fn period(self) -> f32 {
        match self {
            Orbit::A => 1.4,
            Orbit::B => 1.75,
        }
    }

    fn sweep(self) -> f32 {
        match self {
            Orbit::A => 360.0,
            Orbit::B => -360.0,
        }
    }
}

struct TailArc {
    from: (f32, f32),
    to: (f32, f32),
    width: f32,
    opacity: f32,
}

const TAIL_CW: [TailArc; 3] = [
    TailArc {
        from: (13.826, 5.879),
        to: (14.185, 7.568),
        width: 1.6,
        opacity: 0.75,
    },
    TailArc {
        from: (13.016, 4.356),
        to: (13.900, 6.084),
        width: 1.35,
        opacity: 0.5,
    },
    TailArc {
        from: (11.817, 3.114),
        to: (13.140, 4.533),
        width: 1.1,
        opacity: 0.28,
    },
];

const TAIL_CCW: [TailArc; 3] = [
    TailArc {
        from: (14.185, 8.432),
        to: (13.826, 10.121),
        width: 1.6,
        opacity: 0.75,
    },
    TailArc {
        from: (13.900, 9.916),
        to: (13.016, 11.644),
        width: 1.35,
        opacity: 0.5,
    },
    TailArc {
        from: (13.140, 11.467),
        to: (11.817, 12.886),
        width: 1.1,
        opacity: 0.28,
    },
];

const DEPTH_A: [(f32, f32, f32); 4] = [
    (0.0, 0.88, 1.0),
    (0.183, 1.0, 1.12),
    (0.683, 0.68, 0.86),
    (1.0, 0.88, 1.0),
];

const DEPTH_B: [(f32, f32, f32); 4] = [
    (0.0, 0.9, 1.02),
    (0.15, 1.0, 1.12),
    (0.65, 0.68, 0.86),
    (1.0, 0.9, 1.02),
];

fn paint_scene(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    color: Rgba,
    state: SpinnerState,
    dt: f32,
    elapsed: f32,
    reduce_motion: bool,
) {
    let scale = bounds.size.width.as_f32().min(bounds.size.height.as_f32()) / 16.0;
    if scale <= 0.0 {
        return;
    }
    let working = state == SpinnerState::Working;
    let morph = if reduce_motion {
        1.0
    } else {
        css_morph(clamp01(dt / 0.58))
    };
    let opacity_t = if reduce_motion {
        1.0
    } else {
        css_ease(clamp01(dt / 0.42))
    };
    let translate_t = if reduce_motion {
        1.0
    } else {
        css_ease_out(clamp01(dt / 0.42))
    };
    let tail_t = if reduce_motion {
        1.0
    } else {
        css_ease(clamp01(dt / 0.38))
    };

    paint_tracks(window, bounds, color, scale, working, morph, opacity_t);
    for orbit in [Orbit::A, Orbit::B] {
        paint_orbit(
            window,
            bounds,
            color,
            scale,
            orbit,
            working,
            elapsed,
            reduce_motion,
            morph,
            translate_t,
            tail_t,
        );
    }
    paint_core(
        window,
        bounds,
        color,
        scale,
        working,
        elapsed,
        reduce_motion,
        morph,
        opacity_t,
        translate_t,
    );
}

fn paint_tracks(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    color: Rgba,
    scale: f32,
    working: bool,
    morph: f32,
    opacity_t: f32,
) {
    let tracks_scale = blend(0.45, 1.0, working, morph);
    let tracks_opacity = blend(0.0, 0.65, working, opacity_t);
    let alpha = color.a * tracks_opacity;
    if tracks_scale <= 0.001 || alpha <= 0.001 {
        return;
    }
    for tilt in [-45.0_f32, 45.0_f32] {
        let points = ellipse_points(ELLIPSE_RX, ELLIPSE_RY, tilt, tracks_scale);
        paint_stroke(
            window,
            &to_pixels(bounds, &points, scale),
            1.25 * tracks_scale * scale,
            color.alpha(alpha),
            true,
            LineCap::Round,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_orbit(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    color: Rgba,
    scale: f32,
    orbit: Orbit,
    working: bool,
    elapsed: f32,
    reduce_motion: bool,
    morph: f32,
    translate_t: f32,
    tail_t: f32,
) {
    let tx = blend(orbit.loading_tx(), 0.0, working, morph);
    let tilt = blend(0.0, orbit.working_tilt(), working, morph);
    let bob = if reduce_motion {
        0.0
    } else if working {
        loading_bob(elapsed, orbit.tail_delay()) * (1.0 - translate_t)
    } else {
        loading_bob(elapsed, orbit.tail_delay())
    };
    let theta = orbit_angle(elapsed, orbit, reduce_motion);
    let tail_opacity = blend(0.0, 1.0, working, tail_t);
    if tail_opacity > 0.001 {
        for arc in orbit.tail() {
            let points = arc_points(arc, theta, tx, tilt);
            let width = arc.width * scale * TAIL_STROKE_SCALE;
            let alpha = color.a * arc.opacity * tail_opacity;
            paint_stroke(
                window,
                &to_pixels(bounds, &points, scale),
                width,
                color.alpha(alpha),
                false,
                LineCap::Round,
            );
        }
    }
    let arm = blend(0.0, 1.0, working, morph);
    let radians = theta.to_radians();
    let local = (
        ELLIPSE_RX * radians.cos() * arm,
        ELLIPSE_RY * radians.sin() * arm + bob,
    );
    let center = orbit_point(local, tx, tilt);
    let (opacity, dot_scale) = if reduce_motion {
        (1.0, 1.0)
    } else if working {
        depth_frame(elapsed, orbit)
    } else {
        (load_fade(elapsed, orbit.tail_delay()), 1.0)
    };
    paint_circle(
        window,
        to_pixel(bounds, center, scale),
        ELECTRON_DIAMETER * 0.5 * dot_scale * scale,
        color.alpha(color.a * opacity),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_core(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    color: Rgba,
    scale: f32,
    working: bool,
    elapsed: f32,
    reduce_motion: bool,
    morph: f32,
    opacity_t: f32,
    translate_t: f32,
) {
    let core_base = blend(0.73, 1.0, working, morph);
    let core_scale = if working {
        if reduce_motion {
            1.0
        } else {
            core_base * core_pulse(elapsed)
        }
    } else {
        core_base
    };
    let core_opacity = if reduce_motion || working {
        1.0
    } else {
        load_fade(elapsed, 0.26)
    };
    let bob = if reduce_motion {
        0.0
    } else if working {
        loading_bob(elapsed, 0.26) * (1.0 - translate_t)
    } else {
        loading_bob(elapsed, 0.26)
    };
    let center = to_pixel(bounds, (CENTER.0, CENTER.1 + bob), scale);
    let halo_opacity = blend(0.0, 0.15, working, opacity_t);
    if halo_opacity > 0.001 {
        paint_circle(
            window,
            center,
            CORE_DIAMETER * 1.9 * 0.5 * core_scale * scale,
            color.alpha(color.a * halo_opacity),
        );
    }
    paint_circle(
        window,
        center,
        CORE_DIAMETER * 0.5 * core_scale * scale,
        color.alpha(color.a * core_opacity),
    );
}

fn ellipse_points(rx: f32, ry: f32, tilt_deg: f32, scale_about_center: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 64;
    let (sin_t, cos_t) = tilt_deg.to_radians().sin_cos();
    (0..STEPS)
        .map(|index| {
            let angle = TAU * index as f32 / STEPS as f32;
            let (sin_a, cos_a) = angle.sin_cos();
            let x = rx * cos_a;
            let y = ry * sin_a;
            let rotated = (cos_t * x - sin_t * y, sin_t * x + cos_t * y);
            (
                CENTER.0 + rotated.0 * scale_about_center,
                CENTER.1 + rotated.1 * scale_about_center,
            )
        })
        .collect()
}

fn arc_points(arc: &TailArc, rotor_deg: f32, tx: f32, tilt_deg: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 12;
    let start = (arc.from.1 - CENTER.1).atan2(arc.from.0 - CENTER.0);
    let mut end = (arc.to.1 - CENTER.1).atan2(arc.to.0 - CENTER.0);
    if end <= start {
        end += TAU;
    }
    let (sin_r, cos_r) = rotor_deg.to_radians().sin_cos();
    (0..=STEPS)
        .map(|index| {
            let angle = start + (end - start) * index as f32 / STEPS as f32;
            // 尾迹圆弧位于半径 6.2 的正圆上，压扁由 tail 容器的 scaleY 完成。
            let point = (ELLIPSE_RX * angle.cos(), ELLIPSE_RX * angle.sin());
            let rotated = (
                cos_r * point.0 - sin_r * point.1,
                sin_r * point.0 + cos_r * point.1,
            );
            let squashed = (rotated.0, rotated.1 * TAIL_SQUASH);
            orbit_point(squashed, tx, tilt_deg)
        })
        .collect()
}

/// 把相对轨道中心的局部坐标映射到 16 单位空间。
fn orbit_point(local: (f32, f32), tx: f32, tilt_deg: f32) -> (f32, f32) {
    let (sin_t, cos_t) = tilt_deg.to_radians().sin_cos();
    (
        CENTER.0 + tx + cos_t * local.0 - sin_t * local.1,
        CENTER.1 + sin_t * local.0 + cos_t * local.1,
    )
}

fn to_pixel(bounds: Bounds<Pixels>, unit: (f32, f32), scale: f32) -> (f32, f32) {
    (
        bounds.origin.x.as_f32() + unit.0 * scale,
        bounds.origin.y.as_f32() + unit.1 * scale,
    )
}

fn to_pixels(bounds: Bounds<Pixels>, points: &[(f32, f32)], scale: f32) -> Vec<(f32, f32)> {
    points
        .iter()
        .map(|&unit| to_pixel(bounds, unit, scale))
        .collect()
}

fn paint_circle(window: &mut Window, center: (f32, f32), radius: f32, color: Rgba) {
    if radius <= 0.0 || color.a <= 0.001 {
        return;
    }
    let (cx, cy) = center;
    let k = 0.552_284_8 * radius;
    let at = |x: f32, y: f32| point(px(x), px(y));
    let mut builder = PathBuilder::fill();
    builder.move_to(at(cx + radius, cy));
    builder.cubic_bezier_to(
        at(cx, cy + radius),
        at(cx + radius, cy + k),
        at(cx + k, cy + radius),
    );
    builder.cubic_bezier_to(
        at(cx - radius, cy),
        at(cx - k, cy + radius),
        at(cx - radius, cy + k),
    );
    builder.cubic_bezier_to(
        at(cx, cy - radius),
        at(cx - radius, cy - k),
        at(cx - k, cy - radius),
    );
    builder.cubic_bezier_to(
        at(cx + radius, cy),
        at(cx + k, cy - radius),
        at(cx + radius, cy - k),
    );
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_stroke(
    window: &mut Window,
    points: &[(f32, f32)],
    width: f32,
    color: Rgba,
    closed: bool,
    line_cap: LineCap,
) {
    if points.len() < 2 || width <= 0.0 || color.a <= 0.001 {
        return;
    }
    let style = PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    });
    let mut builder = PathBuilder::stroke(px(width)).with_style(style);
    builder.move_to(point(px(points[0].0), px(points[0].1)));
    for &(x, y) in &points[1..] {
        builder.line_to(point(px(x), px(y)));
    }
    if closed {
        builder.close();
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn blend(loading: f32, working: f32, is_working: bool, progress: f32) -> f32 {
    if is_working {
        lerp(loading, working, progress)
    } else {
        lerp(working, loading, progress)
    }
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn phase(elapsed: f32, period: f32, delay: f32) -> f32 {
    ((elapsed + delay) / period).rem_euclid(1.0)
}

fn loading_bob(elapsed: f32, delay: f32) -> f32 {
    let p = phase(elapsed, 1.5, delay);
    let amount = if p < 0.5 {
        css_ease_in_out(p * 2.0)
    } else {
        css_ease_in_out((1.0 - p) * 2.0)
    };
    lerp(1.45, -1.45, amount)
}

fn load_fade(elapsed: f32, delay: f32) -> f32 {
    let p = phase(elapsed, 1.5, delay);
    let slot = p * 4.0;
    let index = (slot.floor() as i32).rem_euclid(4);
    let local = css_ease_in_out(slot.fract());
    if index % 2 == 0 {
        lerp(0.54, 1.0, local)
    } else {
        lerp(1.0, 0.54, local)
    }
}

fn core_pulse(elapsed: f32) -> f32 {
    let p = phase(elapsed, 1.15, 0.0);
    let amount = if p < 0.5 {
        css_ease_in_out(p * 2.0)
    } else {
        css_ease_in_out((1.0 - p) * 2.0)
    };
    lerp(0.94, 1.06, amount)
}

fn orbit_angle(elapsed: f32, orbit: Orbit, reduce_motion: bool) -> f32 {
    if reduce_motion {
        orbit.base_angle()
    } else {
        orbit.base_angle() + orbit.sweep() * phase(elapsed, orbit.period(), 0.0)
    }
}

fn depth_frame(elapsed: f32, orbit: Orbit) -> (f32, f32) {
    let stops = match orbit {
        Orbit::A => &DEPTH_A,
        Orbit::B => &DEPTH_B,
    };
    let p = phase(elapsed, orbit.period(), 0.0);
    for pair in stops.windows(2) {
        let (from, to) = (&pair[0], &pair[1]);
        if p <= to.0 {
            let t = if to.0 > from.0 {
                (p - from.0) / (to.0 - from.0)
            } else {
                0.0
            };
            return (lerp(from.1, to.1, t), lerp(from.2, to.2, t));
        }
    }
    let last = stops[stops.len() - 1];
    (last.1, last.2)
}

fn css_morph(x: f32) -> f32 {
    cubic_bezier(0.22, 1.22, 0.36, 1.0, x)
}

fn css_ease(x: f32) -> f32 {
    cubic_bezier(0.25, 0.1, 0.25, 1.0, x)
}

fn css_ease_out(x: f32) -> f32 {
    cubic_bezier(0.0, 0.0, 0.58, 1.0, x)
}

fn css_ease_in_out(x: f32) -> f32 {
    cubic_bezier(0.42, 0.0, 0.58, 1.0, x)
}

fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = clamp01(x);
    let mut lo = 0.0;
    let mut hi = 1.0;
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        if bezier_axis(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier_axis((lo + hi) * 0.5, y1, y2)
}

fn bezier_axis(t: f32, p1: f32, p2: f32) -> f32 {
    let inverse = 1.0 - t;
    3.0 * inverse * inverse * t * p1 + 3.0 * inverse * t * t * p2 + t * t * t
}
