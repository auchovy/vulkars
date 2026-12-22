// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Tri-Body Lemniscate（Möbius）加载指示器。
//!
//! 对应 vulkara `packages/ui/src/components/spinner` 的 `mobius` 变体：
//! 16 单位坐标系中，`loading` 显示三个沿弧线轮流跃迁的光点，`working`
//! 显示 ∞ 形轨道与三组带渐淡尾迹的粒子。所有动画共用同一时间基准，状态
//! 切换按 CSS transition 的时长与缓动过渡。

use std::f32::consts::TAU;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, PathBuilder,
    Pixels, Rgba, Style, Window, point, px,
};

const SIZE: f32 = 18.0;
const CENTER: f32 = 8.0;
const RUN_PERIOD: f32 = 1.85;
const LOAD_PERIOD: f32 = 1.935;
const TRACK_STROKE: f32 = 1.05;
const LOAD_DOT_RADIUS: f32 = 1.32;
const MOBIUS_PHASES: [f32; 3] = [0.0, 0.3226, 0.6774];
const MOBIUS_LAG: f32 = 0.095 / TAU;
const MOBIUS_ORDER: [f32; 4] = [7.0, 4.0, 2.0, 0.0];
const LOAD_DELAYS: [f32; 3] = [0.0, 2.0 / 3.0, 1.0 / 3.0];
const LOAD_STATIC: [Pt; 3] = [pt(3.7, 8.0), pt(8.0, 8.0), pt(12.3, 8.0)];

/// 16 单位坐标系里的点。
#[derive(Clone, Copy)]
struct Pt {
    x: f32,
    y: f32,
}

const fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

const MOBIUS_START: Pt = pt(13.8, 8.0);

/// 16 段三次贝塞尔组成的 ∞ 形轨道；每项为（控制点一、控制点二、终点）。
const MOBIUS_CURVES: [(Pt, Pt, Pt); 16] = [
    (pt(13.8, 8.82), pt(13.305, 9.582), pt(12.674, 9.932)),
    (pt(12.043, 10.282), pt(11.331, 10.27), pt(10.734, 10.088)),
    (pt(10.138, 9.906), pt(9.636, 9.567), pt(9.197, 9.195)),
    (pt(8.759, 8.822), pt(8.38, 8.41), pt(8.0, 8.0)),
    (pt(7.62, 7.59), pt(7.241, 7.178), pt(6.803, 6.805)),
    (pt(6.364, 6.433), pt(5.862, 6.094), pt(5.266, 5.912)),
    (pt(4.669, 5.73), pt(3.957, 5.718), pt(3.326, 6.068)),
    (pt(2.695, 6.418), pt(2.2, 7.18), pt(2.2, 8.0)),
    (pt(2.2, 8.82), pt(2.695, 9.582), pt(3.326, 9.932)),
    (pt(3.957, 10.282), pt(4.669, 10.27), pt(5.266, 10.088)),
    (pt(5.862, 9.906), pt(6.364, 9.567), pt(6.803, 9.195)),
    (pt(7.241, 8.822), pt(7.62, 8.41), pt(8.0, 8.0)),
    (pt(8.38, 7.59), pt(8.759, 7.178), pt(9.197, 6.805)),
    (pt(9.636, 6.433), pt(10.138, 6.094), pt(10.734, 5.912)),
    (pt(11.331, 5.73), pt(12.043, 5.718), pt(12.674, 6.068)),
    (pt(13.305, 6.418), pt(13.8, 7.18), pt(13.8, 8.0)),
];

/// 三个 loading 光点的跃迁关键帧，百分比与 16 单位坐标。
const LOAD_KEYFRAMES: [(f32, Pt); 17] = [
    (0.0, pt(3.7, 8.0)),
    (4.167, pt(4.07, 7.583)),
    (8.333, pt(5.044, 6.539)),
    (12.5, pt(6.421, 5.402)),
    (16.667, pt(8.0, 4.9)),
    (20.833, pt(9.579, 5.402)),
    (25.0, pt(10.956, 6.539)),
    (29.167, pt(11.93, 7.583)),
    (33.333, pt(12.3, 8.0)),
    (41.667, pt(11.628, 8.0)),
    (50.0, pt(10.15, 8.0)),
    (58.333, pt(8.672, 8.0)),
    (66.667, pt(8.0, 8.0)),
    (75.0, pt(7.328, 8.0)),
    (83.333, pt(5.85, 8.0)),
    (91.667, pt(4.372, 8.0)),
    (100.0, pt(3.7, 8.0)),
];

/// spinner 的两种形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerState {
    /// 等待输出：三个跃迁光点。
    Loading,
    /// 处理中：∞ 形轨道与彗尾粒子。
    Working,
}

/// 18×18 的 Möbius 指示器，`id` 需在同一作用域内稳定且唯一。
pub fn spinner(color: Rgba, state: SpinnerState, id: impl Into<ElementId>) -> Spinner {
    Spinner {
        id: id.into(),
        color,
        state,
    }
}

pub struct Spinner {
    id: ElementId,
    color: Rgba,
    state: SpinnerState,
}

struct SpinnerClock {
    state: SpinnerState,
    changed_at: Instant,
    /// 当前状态开始时（或最近一次切换时）的动画时刻，用来冻结淡出中的另一层。
    frozen_elapsed: f32,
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
        style.size.width = px(SIZE).into();
        style.size.height = px(SIZE).into();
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
        let elapsed = if reduce_motion {
            0.0
        } else {
            animation_elapsed(now)
        };
        let (dt, frozen) = match id {
            Some(global_id) => {
                window.with_element_state(global_id, |previous: Option<SpinnerClock>, _window| {
                    let mut clock = previous.unwrap_or(SpinnerClock {
                        state,
                        changed_at: now - Duration::from_secs(2),
                        frozen_elapsed: elapsed,
                    });
                    if clock.state != state {
                        clock.state = state;
                        clock.changed_at = now;
                        clock.frozen_elapsed = elapsed;
                    }
                    let dt = if now > clock.changed_at {
                        (now - clock.changed_at).as_secs_f32()
                    } else {
                        0.0
                    };
                    ((dt, clock.frozen_elapsed), clock)
                })
            }
            None => (0.0, elapsed),
        };
        paint_scene(
            window,
            bounds,
            self.color,
            Transition {
                state,
                dt,
                elapsed,
                frozen,
                reduce_motion,
            },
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

struct Transition {
    state: SpinnerState,
    dt: f32,
    elapsed: f32,
    frozen: f32,
    reduce_motion: bool,
}

struct Scene {
    bounds: Bounds<Pixels>,
    color: Rgba,
    scale: f32,
    working: bool,
    reduce_motion: bool,
}

fn paint_scene(window: &mut Window, bounds: Bounds<Pixels>, color: Rgba, transition: Transition) {
    let scale = bounds.size.width.as_f32().min(bounds.size.height.as_f32()) / 16.0;
    if scale <= 0.0 {
        return;
    }
    let working = transition.state == SpinnerState::Working;
    let reduce_motion = transition.reduce_motion;
    let morph = if reduce_motion {
        1.0
    } else {
        css_morph(clamp01(transition.dt / 0.58))
    };
    let opacity_t = if reduce_motion {
        1.0
    } else {
        css_ease(clamp01(transition.dt / 0.42))
    };
    let runner_elapsed = if working {
        transition.elapsed
    } else {
        transition.frozen
    };
    let load_elapsed = if working {
        transition.frozen
    } else {
        transition.elapsed
    };
    let scene = Scene {
        bounds,
        color,
        scale,
        working,
        reduce_motion,
    };
    scene.paint_track(window, morph, opacity_t);
    scene.paint_runners(window, opacity_t, runner_elapsed);
    scene.paint_load_dots(window, opacity_t, load_elapsed);
}

impl Scene {
    fn paint_track(&self, window: &mut Window, morph: f32, opacity_t: f32) {
        let track_scale = blend(0.45, 1.0, self.working, morph);
        let track_opacity = blend(0.0, 0.65, self.working, opacity_t);
        if track_opacity <= 0.001 {
            return;
        }
        let map = |unit: Pt| {
            let x = CENTER + (unit.x - CENTER) * track_scale;
            let y = CENTER + (unit.y - CENTER) * track_scale;
            let pixel = to_pixel(self.bounds, pt(x, y), self.scale);
            point(px(pixel.0), px(pixel.1))
        };
        let mut builder = PathBuilder::stroke(px(TRACK_STROKE * track_scale * self.scale));
        builder.move_to(map(MOBIUS_START));
        for &(control_a, control_b, end) in &MOBIUS_CURVES {
            builder.cubic_bezier_to(map(end), map(control_a), map(control_b));
        }
        if let Ok(path) = builder.build() {
            let alpha = self.color.a * track_opacity;
            window.paint_path(path, self.color.alpha(alpha));
        }
    }

    fn paint_runners(&self, window: &mut Window, opacity_t: f32, elapsed: f32) {
        let orbit_opacity = blend(0.0, 1.0, self.working, opacity_t);
        if orbit_opacity <= 0.001 {
            return;
        }
        for base_phase in MOBIUS_PHASES {
            for lag in MOBIUS_ORDER {
                let phase = (base_phase - lag * MOBIUS_LAG + 1.0).rem_euclid(1.0);
                let radius = if lag == 0.0 {
                    1.32
                } else {
                    1.2 * (1.0 - lag / 11.0)
                };
                let opacity = if lag == 0.0 {
                    0.98
                } else {
                    (1.0 - lag / 10.0) * 0.36
                };
                let advance = if self.reduce_motion {
                    phase
                } else {
                    (elapsed / RUN_PERIOD + phase).rem_euclid(1.0)
                };
                let point = mobius_point_at(advance);
                let alpha = self.color.a * opacity * orbit_opacity;
                paint_circle(
                    window,
                    to_pixel(self.bounds, point, self.scale),
                    radius * self.scale,
                    self.color.alpha(alpha),
                );
            }
        }
    }

    fn paint_load_dots(&self, window: &mut Window, opacity_t: f32, elapsed: f32) {
        let load_opacity = blend(1.0, 0.0, self.working, opacity_t);
        if load_opacity <= 0.001 {
            return;
        }
        for (index, delay) in LOAD_DELAYS.iter().enumerate() {
            let unit = if self.reduce_motion {
                LOAD_STATIC[index]
            } else {
                let advance = (elapsed / LOAD_PERIOD + delay).rem_euclid(1.0);
                load_dot_at(advance)
            };
            let alpha = self.color.a * load_opacity;
            paint_circle(
                window,
                to_pixel(self.bounds, unit, self.scale),
                LOAD_DOT_RADIUS * self.scale,
                self.color.alpha(alpha),
            );
        }
    }
}

struct ArcSample {
    distance: f32,
    point: Pt,
}

struct ArcTable {
    samples: Vec<ArcSample>,
    total: f32,
}

/// 把 ∞ 轨道按弧长采样，供 CSS 的 `offset-distance` 百分比定位使用。
fn arc_table() -> &'static ArcTable {
    static TABLE: OnceLock<ArcTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        const STEPS: usize = 32;
        let mut samples = Vec::with_capacity(MOBIUS_CURVES.len() * STEPS + 1);
        let mut from = MOBIUS_START;
        let mut distance = 0.0;
        samples.push(ArcSample {
            distance,
            point: from,
        });
        for &(control_a, control_b, end) in &MOBIUS_CURVES {
            let mut previous = from;
            for step in 1..=STEPS {
                let t = step as f32 / STEPS as f32;
                let point = cubic_point(from, control_a, control_b, end, t);
                let dx = point.x - previous.x;
                let dy = point.y - previous.y;
                distance += (dx * dx + dy * dy).sqrt();
                samples.push(ArcSample { distance, point });
                previous = point;
            }
            from = end;
        }
        ArcTable {
            samples,
            total: distance,
        }
    })
}

fn mobius_point_at(advance: f32) -> Pt {
    let table = arc_table();
    if advance <= 0.0 {
        return MOBIUS_START;
    }
    if advance >= 1.0 {
        return table.samples[table.samples.len() - 1].point;
    }
    let target = table.total * advance;
    let index = table
        .samples
        .partition_point(|sample| sample.distance < target);
    if index == 0 {
        return table.samples[0].point;
    }
    let previous = &table.samples[index - 1];
    let next = &table.samples[index.min(table.samples.len() - 1)];
    let span = next.distance - previous.distance;
    let t = if span > f32::EPSILON {
        (target - previous.distance) / span
    } else {
        0.0
    };
    pt(
        lerp(previous.point.x, next.point.x, t),
        lerp(previous.point.y, next.point.y, t),
    )
}

fn load_dot_at(advance: f32) -> Pt {
    let percent = clamp01(advance) * 100.0;
    for pair in LOAD_KEYFRAMES.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if percent <= to.0 {
            let span = to.0 - from.0;
            let t = if span > f32::EPSILON {
                (percent - from.0) / span
            } else {
                0.0
            };
            return pt(lerp(from.1.x, to.1.x, t), lerp(from.1.y, to.1.y, t));
        }
    }
    LOAD_KEYFRAMES[LOAD_KEYFRAMES.len() - 1].1
}

fn cubic_point(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f32) -> Pt {
    let inverse = 1.0 - t;
    let b0 = inverse * inverse * inverse;
    let b1 = 3.0 * inverse * inverse * t;
    let b2 = 3.0 * inverse * t * t;
    let b3 = t * t * t;
    pt(
        p0.x * b0 + p1.x * b1 + p2.x * b2 + p3.x * b3,
        p0.y * b0 + p1.y * b1 + p2.y * b2 + p3.y * b3,
    )
}

fn to_pixel(bounds: Bounds<Pixels>, unit: Pt, scale: f32) -> (f32, f32) {
    (
        bounds.origin.x.as_f32() + unit.x * scale,
        bounds.origin.y.as_f32() + unit.y * scale,
    )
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

fn css_morph(x: f32) -> f32 {
    cubic_bezier(0.22, 1.22, 0.36, 1.0, x)
}

fn css_ease(x: f32) -> f32 {
    cubic_bezier(0.25, 0.1, 0.25, 1.0, x)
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
