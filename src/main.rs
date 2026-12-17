// 直接作为 Windows 图形程序启动，不创建或附着终端，避免关闭终端时卡片一起退出。
#![cfg_attr(windows, windows_subsystem = "windows")]

// livecard — 按华为天气 APK (weather3d) 的真实结构复刻的桌面天气卡片。
//
// APK 的做法：
//   FrameLayout(UI) + GLSurfaceView(WeatherView)
//   WeatherView = OpenGL ES 3，背景贴图 + 精灵队列(云/雾) + CPU 粒子(雨/雪/星)
//   新旧 GL 场景用 600ms alpha 交叉淡入
//   所有贴图预乘 Alpha，glBlend(ONE, ONE_MINUS_SRC_ALPHA)
//
// 这里一一对应：
//   winit 透明窗口 + wgpu surface
//   离屏 A/B 两张纹理 = 新旧两个 GL 场景
//   精灵实例渲染器 = gd3/base.vert/base.frag
//   云/雾精灵队列 = weather3d/model/a + model/b
//   雨/雪粒子 = weather3d/weather/e + f + particular.vert
//   egui = Android View 那一层 UI
//   最终合成 pass 统一做圆角裁剪（避免 DWM 与 shader 重复裁剪产生白边）

use std::collections::HashMap;
use std::sync::Arc;

mod thunder;
mod weather_data;
mod qweather;
mod location_ui;
mod settings_window;
mod autostart;
mod diagnostics;
mod weather_cache;
mod notifications;
mod card_ui;
mod precipitation_ui;
mod window_theme;
mod theme_palette;
mod window_brand;
mod business;
mod business_ui;
mod ui_feedback;
mod countdown;
mod countdown_ui;
mod timer;
mod timer_ui;
mod cards;
mod calendar;
mod calendar_ui;
mod extra_cards_ui;
#[cfg(windows)]
mod business_window;
#[cfg(windows)]
mod single_instance;
#[cfg(windows)]
mod desktop;

use bytemuck::{Pod, Zeroable};
use egui::text::{FontData, FontDefinitions, FontFamily};
use egui_wgpu::{Renderer as EguiRenderer, RendererOptions, ScreenDescriptor};
use egui_winit::State as EguiWinitState;
use tray_icon::{menu::{CheckMenuItem, MenuEvent, MenuItem, PredefinedMenuItem, Submenu}, TrayIcon, TrayIconBuilder, TrayIconEvent};
use wgpu::util::DeviceExt;
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow},
    raw_window_handle::HasWindowHandle,
    window::{Window, WindowLevel},
};
#[cfg(windows)]
use winit::platform::windows::{BackdropType, CornerPreference, WindowAttributesExtWindows};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 540;
const RADIUS: f32 = 24.0;
const WIDGET_WIDTH: u32 = 360;
const WIDGET_HEIGHT: u32 = 405;
const FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_millis(33);
const CONTENT_LEFT: f32 = 24.0;
const HOURLY_STEP: f32 = 96.0;

fn hourly_center(index: usize) -> f32 {
    CONTENT_LEFT + 24.0 + index as f32 * HOURLY_STEP
}

// APK 里运动参数以 dp 给出。卡片按 360dp 宽的手机视图等比缩放。
const DP: f32 = WIDTH as f32 / 360.0;

const SCENE_FADE_MS: f32 = 600.0;
const DEMO_SECS: f32 = 6.0;

// 不引入额外依赖的 xorshift 随机数，粒子/精灵抖动用。
fn rnd() -> f32 {
    static STATE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x9E3779B97F4A7C15);
    let mut x = STATE.load(std::sync::atomic::Ordering::Relaxed);
    loop {
        let mut y = x;
        y ^= y << 13;
        y ^= y >> 7;
        y ^= y << 17;
        if STATE
            .compare_exchange_weak(x, y, std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed)
            .is_ok()
        {
            return (y >> 11) as f32 / (1u64 << 53) as f32;
        }
        x = STATE.load(std::sync::atomic::Ordering::Relaxed);
    }
}

macro_rules! hw {
    ($name:literal) => {
        include_bytes!(concat!("../assets/hw/", $name))
    };
}
macro_rules! icon {
    ($name:literal) => {
        include_bytes!(concat!("../assets/icons/", $name))
    };
}

// ---------------------------------------------------------------------------
// 天气 / 场景
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SceneKind {
    Sunny,
    Cloudy,
    Dull,
    Rain,
    Thunder,
    Snow,
    Fog,
    Haze,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
enum Weather {
    Sunny,
    Cloudy,
    Dull,
    Rain,
    Thunder,
    Snow,
    Fog,
    Haze,
}

impl Weather {
    fn scene(self) -> SceneKind {
        // APK 里雷阵雨映射到 RAIN；桌面版扩展为独立雷雨场景。
        match self {
            Self::Sunny => SceneKind::Sunny,
            Self::Cloudy => SceneKind::Cloudy,
            Self::Dull => SceneKind::Dull,
            Self::Rain => SceneKind::Rain,
            Self::Thunder => SceneKind::Thunder,
            Self::Snow => SceneKind::Snow,
            Self::Fog => SceneKind::Fog,
            Self::Haze => SceneKind::Haze,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Sunny => "sunny",
            Self::Cloudy => "mostlycloudy",
            Self::Dull => "cloudy",
            Self::Rain => "lightrain",
            Self::Thunder => "thunderstorms",
            Self::Snow => "snow",
            Self::Fog => "fog",
            Self::Haze => "haze",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Sunny => "晴",
            Self::Cloudy => "多云",
            Self::Dull => "阴",
            Self::Rain => "小雨",
            Self::Thunder => "雷阵雨",
            Self::Snow => "小雪",
            Self::Fog => "雾",
            Self::Haze => "霾",
        }
    }
}

const DEMO: [Weather; 8] = [
    Weather::Sunny,
    Weather::Rain,
    Weather::Thunder,
    Weather::Fog,
    Weather::Cloudy,
    Weather::Snow,
    Weather::Dull,
    Weather::Haze,
];

fn brand_tray_icon() -> Option<tray_icon::Icon> {
    static CACHE: std::sync::OnceLock<Option<(Vec<u8>, u32, u32)>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| load_rgba(include_bytes!("../assets/app.png")))
        .as_ref()
        .and_then(|(rgba, w, h)| tray_icon::Icon::from_rgba(rgba.clone(), *w, *h).ok())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct CardData {
    city: String,
    summary: String,
    status: String,
    notice: String,
    source: String,
    attributions: Vec<String>,
    temp: f32,
    hi: f32,
    lo: f32,
    hourly: [(String, f32, Weather); 5],
    days: [(String, Weather, String, f32, f32); 5],
}

fn empty_card(city: String, status: &str) -> CardData {
    CardData {
        city, summary: "--".into(), status: status.into(), notice: "降水预报待获取".into(), temp: f32::NAN, hi: f32::NAN, lo: f32::NAN,
        source: String::new(), attributions: Vec::new(),
        hourly: std::array::from_fn(|i| ((if i == 0 { "现在" } else { "--" }).into(), f32::NAN, Weather::Dull)),
        days: std::array::from_fn(|i| ((if i == 0 { "今天" } else { "--" }).into(), Weather::Dull, "--".into(), f32::NAN, f32::NAN)),
    }
}

fn temperature(value: f32) -> String {
    if value.is_finite() { format!("{value:.0}°") } else { "--°".into() }
}

fn card_data(w: Weather) -> CardData {
    let (temp, hi, lo) = match w {
        Weather::Sunny => (29.0, 32.0, 19.0),
        Weather::Cloudy => (26.0, 29.0, 20.0),
        Weather::Dull => (23.0, 26.0, 18.0),
        Weather::Rain | Weather::Thunder => (21.0, 24.0, 17.0),
        Weather::Snow => (2.0, 5.0, -4.0),
        Weather::Fog => (18.0, 21.0, 14.0),
        Weather::Haze => (27.0, 30.0, 21.0),
    };
    CardData {
        city: "深圳 · 南山".into(),
        summary: w.label().into(),
        status: "模拟天气 · 演示数据".into(),
        source: String::new(), attributions: Vec::new(),
        notice: match w { Weather::Rain | Weather::Thunder => "演示：约1小时20分钟后下雨", Weather::Snow => "演示：约1小时20分钟后可能下雪", _ => "演示：未来2小时暂无降水" }.into(),
        temp,
        hi,
        lo,
        hourly: [
            ("现在".into(), temp, w),
            ("14时".into(), temp + 1.0, w),
            ("15时".into(), temp + 1.0, w),
            ("16时".into(), temp - 1.0, w),
            ("17时".into(), temp - 2.0, w),
        ],
        days: [
            ("今天".into(), w, w.label().into(), lo, hi),
            ("周二".into(), Weather::Cloudy, "多云".into(), lo + 1.0, hi + 1.0),
            ("周三".into(), Weather::Rain, "小雨".into(), lo - 1.0, hi - 2.0),
            ("周四".into(), Weather::Sunny, "晴".into(), lo + 2.0, hi + 3.0),
            ("周五".into(), Weather::Cloudy, "多云".into(), lo + 1.0, hi + 2.0),
        ],
    }
}

// ---------------------------------------------------------------------------
// 纹理
// ---------------------------------------------------------------------------

struct Tex {
    bind: wgpu::BindGroup,
    w: u32,
    h: u32,
}

fn load_rgba(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let img = reader.decode().ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

// ---------------------------------------------------------------------------
// 精灵实例
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpriteInstance {
    rect: [f32; 4],  // x, y, w, h —— 左上角坐标，y 向下
    uv: [f32; 4],    // u0, v0, u1, v1
    color: [f32; 4], // rgb tint + alpha
    flags: [f32; 4], // x: 模糊, 其余保留
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    screen: [f32; 4], // w, h, radius, _
}

const SPRITE_WGSL: &str = r#"
struct Params { screen: vec4f }
@group(1) @binding(0) var<uniform> params: Params;

struct Out {
  @builtin(position) pos: vec4f,
  @location(0) uv: vec2f,
  @location(1) color: vec4f,
  @location(2) blur: f32,
}

@vertex
fn vs(
  @builtin(vertex_index) vi: u32,
  @location(0) rect: vec4f,
  @location(1) uv: vec4f,
  @location(2) color: vec4f,
  @location(3) flags: vec4f,
) -> Out {
  var corners = array<vec2f, 6>(
    vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0),
    vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0)
  );
  let c = corners[vi];
  let offset = (c - vec2f(0.5)) * rect.zw;
  let angle = flags.y;
  let rotated = vec2f(offset.x * cos(angle) - offset.y * sin(angle),
                      offset.x * sin(angle) + offset.y * cos(angle));
  let p = rect.xy + rect.zw * 0.5 + rotated;
  var o: Out;
  o.pos = vec4f(p.x / params.screen.x * 2.0 - 1.0,
                1.0 - p.y / params.screen.y * 2.0, 0.0, 1.0);
  o.uv = mix(uv.xy, uv.zw, c);
  o.color = color;
  o.blur = flags.x;
  return o;
}

@group(0) @binding(0) var smp: sampler;
@group(0) @binding(1) var tex: texture_2d<f32>;

@fragment
fn fs(i: Out) -> @location(0) vec4f {
  let center = textureSample(tex, smp, i.uv);
  var c = center;
  if (i.blur > 0.001) {
    // 与 APK 的 base_blur.frag 一致：仅对开启模糊的霾层执行 9 点采样，其余精灵仅 1 次采样。
    let s1 = 0.01;
    let s2 = 0.02;
    var b = center * 0.2520;
    b += textureSample(tex, smp, i.uv + vec2f( s1,  s1)) * 0.1530;
    b += textureSample(tex, smp, i.uv + vec2f(-s1,  s1)) * 0.1530;
    b += textureSample(tex, smp, i.uv + vec2f( s1, -s1)) * 0.1530;
    b += textureSample(tex, smp, i.uv + vec2f(-s1, -s1)) * 0.1530;
    b += textureSample(tex, smp, i.uv + vec2f( s2,  s2)) * 0.0340;
    b += textureSample(tex, smp, i.uv + vec2f(-s2,  s2)) * 0.0340;
    b += textureSample(tex, smp, i.uv + vec2f( s2, -s2)) * 0.0340;
    b += textureSample(tex, smp, i.uv + vec2f(-s2, -s2)) * 0.0340;
    c = mix(center, b, i.blur);
  }
  let a = c.a * i.color.a;
  return vec4f(c.rgb * i.color.rgb * a, a);
}
"#;

const COMPOSITE_WGSL: &str = r#"
struct Params { screen: vec4f }
@group(1) @binding(0) var<uniform> params: Params;

struct Out {
  @builtin(position) pos: vec4f,
  @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> Out {
  var p = array<vec2f, 6>(
    vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0),
    vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0)
  );
  let uv = p[vi];
  var o: Out;
  o.pos = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
  o.uv = uv;
  return o;
}

@group(0) @binding(0) var smp: sampler;
@group(0) @binding(1) var tex_prev: texture_2d<f32>;
@group(0) @binding(2) var tex_curr: texture_2d<f32>;

struct Composite { mix: f32 }
@group(2) @binding(0) var<uniform> cp: Composite;

fn sd_round_box(p: vec2f, b: vec2f, r: f32) -> f32 {
  let d = abs(p) - b + vec2f(r);
  return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

@fragment
fn fs(i: Out) -> @location(0) vec4f {
  let a = textureSample(tex_prev, smp, i.uv);
  let b = textureSample(tex_curr, smp, i.uv);
  var c = mix(a, b, cp.mix);
  let half = params.screen.xy * 0.5;
  let d = sd_round_box(i.uv * params.screen.xy - half, half, params.screen.z);
  let aa = max(fwidth(d), 0.001);
  let mask = select(1.0, 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d), params.screen.w > 0.5);
  return vec4f(c.rgb * mask, c.a * mask);
}
"#;

// ---------------------------------------------------------------------------
// 精灵队列 —— 对应 weather3d/model/a.java + model/b.java
// ---------------------------------------------------------------------------

struct Layer {
    tex: &'static str,
    y: f32,      // 中心 y，按卡片高度比例
    alpha: f32,
    speed: f32,  // dp/s
    width: f32,  // 像素
    blur: bool,
}

struct QueueSprite {
    layer: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    alpha: f32,
    speed: f32,
    tex: &'static str,
    blur: bool,
}

struct Queue {
    sprites: Vec<QueueSprite>,
    spacing: f32,
}

impl Queue {
    fn new(layers: &[Layer], start_x: f32, spacing: f32, textures: &HashMap<&'static str, Tex>) -> Self {
        let mut sprites = Vec::new();
        let mut x = start_x - spacing;
        loop {
            x += spacing;
            for (layer, l) in layers.iter().enumerate() {
                if let Some(t) = textures.get(l.tex) {
                    let h = l.width * t.h as f32 / t.w as f32;
                    sprites.push(QueueSprite {
                        layer,
                        x,
                        y: l.y * HEIGHT as f32,
                        w: l.width,
                        h,
                        alpha: l.alpha,
                        speed: l.speed,
                        tex: l.tex,
                        blur: l.blur,
                    });
                }
            }
            if x - start_x - spacing > WIDTH as f32 {
                break;
            }
        }
        Self { sprites, spacing }
    }

    fn update(&mut self, dt: f32) {
        for s in &mut self.sprites {
            s.x -= s.speed * DP * dt;
        }
        // 按图层独立回绕，避免多层不同速度或同列 3 层互相拉宽产生断层。
        let len = self.sprites.len();
        for i in 0..len {
            let layer = self.sprites[i].layer;
            let right_edge = self.sprites[i].x + self.sprites[i].w * 0.5;
            if right_edge < -self.spacing * 0.5 {
                let max_x = self
                    .sprites
                    .iter()
                    .filter(|other| other.layer == layer)
                    .map(|other| other.x)
                    .fold(f32::NEG_INFINITY, f32::max);
                if max_x.is_finite() {
                    self.sprites[i].x = max_x + self.spacing;
                }
            }
        }
    }

    fn collect(&self, out: &mut Vec<(&'static str, SpriteInstance)>) {
        for s in &self.sprites {
            out.push((
                s.tex,
                SpriteInstance {
                    rect: [s.x - s.w * 0.5, s.y - s.h * 0.5, s.w, s.h],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [1.0, 1.0, 1.0, s.alpha],
                    flags: [if s.blur { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
                },
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// CPU 粒子 —— 对应 particular.vert + weather/e.java + weather/f.java
// ---------------------------------------------------------------------------

struct Particle {
    x: f32,
    y: f32,
    z: f32,
    vx: f32,
    vy: f32,
    vz: f32,
    age: f32,
    life: f32,
    size: f32,
    alpha: f32,
    tex: &'static str,
    tall: bool,
    sway: f32,
}

struct ParticleSystem {
    kind: SceneKind,
    particles: Vec<Particle>,
    emit_acc: f32,
    time: f32,
}

impl ParticleSystem {
    fn new(kind: SceneKind) -> Self {
        Self { kind, particles: Vec::new(), emit_acc: 0.0, time: 0.0 }
    }

    fn update(&mut self, dt: f32) {
        self.time += dt;
        let (rate, gravity) = match self.kind {
            SceneKind::Rain => (305.0 * DP, 2000.0 * DP),
            SceneKind::Thunder => (610.0 * DP, 2400.0 * DP),
            _ => (60.0 * DP, 10.0 * DP),
        };
        self.emit_acc += rate * dt;
        let max = if matches!(self.kind, SceneKind::Rain | SceneKind::Thunder) { 4800 } else { 1500 };
        while self.emit_acc >= 1.0 {
            self.emit_acc -= 1.0;
            if self.particles.len() >= max {
                break;
            }
            self.particles.push(self.spawn());
        }

        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.vy += gravity * dt;
            if p.tall {
                p.x += p.vx * dt;
            } else {
                // 雪：轻微横向摆动 + APK 的 air windy
                p.x += (p.vx + (self.time * 1.7 + p.sway).sin() * 8.0 * DP) * dt;
            }
            p.y += p.vy * dt;
            p.z += p.vz * dt;
            p.age += dt;
            if p.age > p.life || p.y > HEIGHT as f32 + 80.0 {
                self.particles.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn spawn(&self) -> Particle {
        let r = rnd;
        if matches!(self.kind, SceneKind::Rain | SceneKind::Thunder) {
            // e.java: 发射盒 1.5w × 0.5h，中心 (0.5w, -0.5h)，深度 500dp
            let size = (6.0 + r() * 12.0) * DP;
            Particle {
                x: WIDTH as f32 * 0.5 + (r() - 0.5) * WIDTH as f32 * 1.5,
                y: -(HEIGHT as f32) * 0.5 + (r() - 0.5) * HEIGHT as f32 * 0.5,
                z: (r() - 0.5) * 500.0 * DP,
                vx: if self.kind == SceneKind::Thunder { -85.0 * DP } else { 0.0 },
                vy: 20.0 * DP * (0.7 + r() * 0.6),
                vz: 0.0,
                age: 0.0,
                life: 4.0,
                size,
                alpha: if self.kind == SceneKind::Thunder { 0.85 } else { 0.7 },
                tex: if r() < 0.5 { "rain_a1" } else { "rain_a2" },
                tall: true,
                sway: 0.0,
            }
        } else {
            // f.java: 连续 BOX 发射，速度 33.33dp，重力 10dp，风 3.75dp
            let names = [
                "snow_0", "snow_2", "snow_3", "snow_4", "snow_5", "snow_6", "snow_7", "snow_8", "snow_9",
            ];
            let idx = (r() * names.len() as f32) as usize;
            Particle {
                x: WIDTH as f32 * 0.5 + (r() - 0.5) * WIDTH as f32 * 1.4,
                y: -(HEIGHT as f32) * 0.5,
                z: (r() - 0.5) * 2000.0 * DP,
                vx: (r() - 0.5) * 3.75 * 2.0 * DP,
                vy: 33.33 * DP * (0.6 + r() * 0.8),
                vz: 0.0,
                age: 0.0,
                life: 12.0,
                size: 3.5 * DP * (0.6 + r() * 1.4),
                alpha: 0.85,
                tex: names[idx.min(names.len() - 1)],
                tall: false,
                sway: r() * std::f32::consts::TAU,
            }
        }
    }

    fn collect(&self, out: &mut Vec<(&'static str, SpriteInstance)>) {
        for p in &self.particles {
            // 透视近似：eye z = 15000，z 越大离相机越近。
            let persp = (15000.0 / (15000.0 - p.z)).clamp(0.75, 1.35);
            let (w, h) = if p.tall { (p.size * persp, p.size * 2.0 * persp) } else { (p.size * persp, p.size * persp) };
            let fade = (1.0 - p.age / p.life).clamp(0.0, 1.0);
            out.push((
                p.tex,
                SpriteInstance {
                    rect: [p.x - w * 0.5, p.y - h * 0.5, w, h],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [1.0, 1.0, 1.0, p.alpha * fade],
                    flags: [0.0, if p.tall { (-p.vx).atan2(p.vy) } else { 0.0 }, 0.0, 0.0],
                },
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// 场景 —— 对应 weather3d/weather/{g,a,b,e,f,c,d}.java
// ---------------------------------------------------------------------------

struct Scene {
    kind: SceneKind,
    queues: Vec<Queue>,
    particles: Option<ParticleSystem>,
    thunder: Option<thunder::ThunderEffect>,
}

impl Scene {
    fn new(kind: SceneKind, textures: &HashMap<&'static str, Tex>) -> Self {
        let w = WIDTH as f32;
        let min = w.min(HEIGHT as f32);
        let mut queues = Vec::new();

        match kind {
            SceneKind::Sunny => {
                // g.java: 白天只有两张静态 quad，不随时间动。
            }
            SceneKind::Cloudy => {
                // a.java: 三层云，宽 min(w,h)*1.5，17dp/s，起始 x=0.15w，间距 1.3*min。
                let layers = [
                    Layer { tex: "cloud_one", y: 0.10, alpha: 1.0, speed: 17.0, width: min * 1.5, blur: false },
                    Layer { tex: "cloud_two", y: 0.20, alpha: 1.0, speed: 17.0, width: min * 1.5, blur: false },
                    Layer { tex: "cloud_three", y: 0.10, alpha: 1.0, speed: 17.0, width: min * 1.5, blur: false },
                ];
                queues.push(Queue::new(&layers, w * 0.15, min * 1.3, textures));
            }
            SceneKind::Dull => {
                // b.java 白天四层：speed / widthRatio / yRatio / alpha / startX / spacing
                let speeds = [17.0, 17.0, 25.0, 25.0];
                let widths = [2.05, 2.25, 3.07, 2.05];
                let ys = [0.10, 0.20, 0.10, 0.24];
                let alphas = [0.30, 0.30, 0.14, 0.20];
                let starts = [0.15, 1.45, 1.26, 1.30];
                let spacings = [2.36, 2.36, 1.38, 1.38];
                let names = ["cloud_one", "cloud_two", "cloud_three", "cloud_three"];
                for i in 0..4 {
                    let layers = [Layer {
                        tex: names[i], y: ys[i], alpha: alphas[i], speed: speeds[i],
                        width: w * widths[i], blur: false,
                    }];
                    queues.push(Queue::new(&layers, w * starts[i], w * spacings[i], textures));
                }
            }
            SceneKind::Fog | SceneKind::Haze => {
                // c.java / d.java：三层雾，Y=0.3/0.2/0.1，间距 0.9w
                let is_haze = kind == SceneKind::Haze;
                let layers = [
                    Layer { tex: "fog_one", y: 0.30, alpha: if is_haze { 0.4 } else { 0.55 }, speed: if is_haze { 32.5 } else { 48.0 }, width: w * if is_haze { 2.4 } else { 2.25 }, blur: is_haze },
                    Layer { tex: "fog_two", y: 0.20, alpha: if is_haze { 0.4 } else { 0.55 }, speed: if is_haze { 32.5 } else { 48.0 }, width: w * if is_haze { 2.4 } else { 2.25 }, blur: is_haze },
                    Layer { tex: "fog_three", y: 0.10, alpha: if is_haze { 0.4 } else { 0.55 }, speed: if is_haze { 32.5 } else { 48.0 }, width: w * if is_haze { 2.4 } else { 2.25 }, blur: is_haze },
                ];
                queues.push(Queue::new(&layers, w * 0.22, w * 0.9, textures));
            }
            SceneKind::Thunder => {
                let layers = [
                    Layer { tex: "cloud_one", y: 0.04, alpha: 0.22, speed: 24.0, width: w * 1.8, blur: false },
                    Layer { tex: "cloud_two", y: 0.14, alpha: 0.16, speed: 32.0, width: w * 2.0, blur: false },
                ];
                queues.push(Queue::new(&layers, w * 0.15, w * 1.4, textures));
            }
            SceneKind::Rain | SceneKind::Snow => {}
        }

        let particles = match kind {
            SceneKind::Rain | SceneKind::Thunder | SceneKind::Snow => Some(ParticleSystem::new(kind)),
            _ => None,
        };
        let thunder = if kind == SceneKind::Thunder { Some(thunder::ThunderEffect::new()) } else { None };
        Self { kind, queues, particles, thunder }
    }

    fn background(&self) -> &'static str {
        match self.kind {
            SceneKind::Sunny => "bg_sunny",
            SceneKind::Cloudy => "bg_mostly_cloudy",
            SceneKind::Dull => "bg_cloudy",
            SceneKind::Rain => "bg_rain",
            SceneKind::Thunder => "bg_thunder",
            SceneKind::Snow => "bg_snow",
            SceneKind::Fog => "bg_fog",
            SceneKind::Haze => "bg_haze",
        }
    }

    fn add_layer(&self) -> &'static str {
        match self.kind {
            SceneKind::Sunny => "add_sunny",
            SceneKind::Cloudy => "add_mostly_cloudy",
            SceneKind::Dull => "add_cloudy",
            SceneKind::Rain | SceneKind::Thunder => "add_rain",
            SceneKind::Snow => "add_snow",
            SceneKind::Fog => "add_fog",
            SceneKind::Haze => "add_haze",
        }
    }

    fn update(&mut self, dt: f32) {
        for q in &mut self.queues {
            q.update(dt);
        }
        if let Some(p) = &mut self.particles {
            p.update(dt);
        }
        if let Some(thunder) = &mut self.thunder { thunder.update(dt); }
    }

    fn collect(&self, out: &mut Vec<(&'static str, SpriteInstance)>, textures: &HashMap<&'static str, Tex>) {
        // 1. 背景 —— APK 的 background.frag 是整屏渐变，上下铺满。
        if textures.contains_key(self.background()) {
            out.push((
                self.background(),
                SpriteInstance {
                    rect: [0.0, 0.0, WIDTH as f32, HEIGHT as f32],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [1.0, 1.0, 1.0, 1.0],
                    flags: [0.0, 0.0, 0.0, 0.0],
                },
            ));
        }

        // 1b. add_weather_background_* 叠加层（APK 的 additive foreground）。
        let add_key = self.add_layer();
        if let Some(add) = textures.get(add_key) {
            let src_aspect = add.w as f32 / add.h as f32;
            let dst_aspect = WIDTH as f32 / HEIGHT as f32;
            let half = ((1.0 - dst_aspect / src_aspect) * 0.5).max(0.0);
            out.push((
                add_key,
                SpriteInstance {
                    rect: [0.0, 0.0, WIDTH as f32, HEIGHT as f32],
                    uv: [half, 0.0, 1.0 - half, 1.0],
                    color: [1.0, 1.0, 1.0, 0.08],
                    flags: [0.0, 0.0, 0.0, 0.0],
                },
            ));
        }

        // 2. 天气层
        if self.kind == SceneKind::Sunny {
            // g.java: 光束宽=屏宽、高按贴图比例；光晕高=屏高、宽按贴图比例。
            if let Some(t) = textures.get("sun_ray") {
                let h = WIDTH as f32 * t.h as f32 / t.w as f32;
                out.push(("sun_ray", SpriteInstance {
                    rect: [0.0, 0.0, WIDTH as f32, h],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [1.0, 1.0, 1.0, 0.14],
                    flags: [0.0, 0.0, 0.0, 0.0],
                }));
            }
            if let Some(t) = textures.get("sun_flare") {
                let w = HEIGHT as f32 * t.w as f32 / t.h as f32;
                out.push(("sun_flare", SpriteInstance {
                    rect: [0.0, 0.0, w, HEIGHT as f32],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [1.0, 1.0, 1.0, 0.18],
                    flags: [0.0, 0.0, 0.0, 0.0],
                }));
            }
        }

        for q in &self.queues {
            q.collect(out);
        }
        if let Some(p) = &self.particles {
            p.collect(out);
        }
        if let Some(thunder) = &self.thunder { thunder.collect(out); }

        // 3. 底部渐变遮罩 —— Base.s() 返回 RectF(0, 0.82, 1, 1)
        if matches!(self.kind, SceneKind::Rain | SceneKind::Thunder) {
            out.push(("bottom_fade", SpriteInstance {
                rect: [0.0, HEIGHT as f32 * 0.82, WIDTH as f32, HEIGHT as f32 * 0.18],
                uv: [0.0, 0.0, 1.0, 1.0],
                color: [1.0, 1.0, 1.0, 1.0],
                flags: [0.0, 0.0, 0.0, 0.0],
            }));
        }
    }
}

// ---------------------------------------------------------------------------
// GPU 管线
// ---------------------------------------------------------------------------

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sampler: wgpu::Sampler,
    sprite_layout: wgpu::BindGroupLayout,
    sprite_pipeline: wgpu::RenderPipeline,
    uniform_bind: wgpu::BindGroup,
    clip_uniform_bind: wgpu::BindGroup,
    mix_buf: wgpu::Buffer,
    mix_bind: wgpu::BindGroup,
    off_a: wgpu::TextureView,
    off_b: wgpu::TextureView,
    comp_layout: wgpu::BindGroupLayout,
    comp_pipeline: wgpu::RenderPipeline,
    comp_bind_a: wgpu::BindGroup,
    composed: wgpu::TextureView,
    clip_bind: wgpu::BindGroup,
    composed_size: PhysicalSize<u32>,
    textures: HashMap<&'static str, Tex>,
    sprite_buf: std::cell::RefCell<(wgpu::Buffer, usize)>,
    egui: EguiRenderer,
}

impl Gpu {
    fn new(device: wgpu::Device, queue: wgpu::Queue, surface_format: wgpu::TextureFormat, size: PhysicalSize<u32>) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let sprite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite-tex"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("params"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let mix_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mix"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite"),
            bind_group_layouts: &[Some(&sprite_layout), Some(&uniform_layout)],
            immediate_size: 0,
        });
        let sprite_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite.wgsl"),
            source: wgpu::ShaderSource::Wgsl(SPRITE_WGSL.into()),
        });
        let sprite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &sprite_module,
                entry_point: Some("vs"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SpriteInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 2 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 3 },
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sprite_module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("params"),
            contents: bytemuck::cast_slice(&[Params {
                screen: [WIDTH as f32, HEIGHT as f32, RADIUS, 0.0],
            }]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let uniform_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("params"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let clip_uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("final-round-mask"),
            contents: bytemuck::cast_slice(&[Params {
                screen: [WIDTH as f32, HEIGHT as f32, RADIUS, 1.0],
            }]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let clip_uniform_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("final-round-mask"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: clip_uniform.as_entire_binding() }],
        });

        let mix_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mix"),
            contents: bytemuck::cast_slice(&[1.0f32]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let mix_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mix"),
            layout: &mix_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mix_buf.as_entire_binding() }],
        });

        let off_desc = wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let off_a = device.create_texture(&off_desc).create_view(&Default::default());
        let off_b = device.create_texture(&off_desc).create_view(&Default::default());

        let comp_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let comp_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("composite"),
            bind_group_layouts: &[Some(&comp_layout), Some(&uniform_layout), Some(&mix_layout)],
            immediate_size: 0,
        });
        let comp_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite.wgsl"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITE_WGSL.into()),
        });
        let comp_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("composite"),
            layout: Some(&comp_pipe_layout),
            vertex: wgpu::VertexState {
                module: &comp_module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::Zero,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::Zero,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let mk_comp = |prev: &wgpu::TextureView, curr: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("composite-bind"),
                layout: &comp_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(prev) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(curr) },
                ],
            })
        };
        let comp_bind_a = mk_comp(&off_a, &off_b);
        // 文字在最终物理分辨率绘制，最后统一裁掉所有图层的四角。
        let composed = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("composed-ui"),
            size: wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
            format: surface_format,
            ..off_desc.clone()
        }).create_view(&Default::default());
        let clip_bind = mk_comp(&composed, &composed);

        let initial_cap = 1024usize;
        let sprite_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprites-reusable"),
            size: (initial_cap * std::mem::size_of::<SpriteInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let egui = EguiRenderer::new(&device, surface_format, RendererOptions::default());
        let mut gpu = Self {
            device,
            queue,
            sampler,
            sprite_layout,
            sprite_pipeline,
            uniform_bind,
            clip_uniform_bind,
            mix_buf,
            mix_bind,
            off_a,
            off_b,
            comp_layout,
            comp_pipeline,
            comp_bind_a,
            composed,
            clip_bind,
            composed_size: size,
            textures: HashMap::new(),
            sprite_buf: std::cell::RefCell::new((sprite_buf, initial_cap)),
            egui,
        };
        gpu.load_base_textures();
        gpu
    }

    fn put_tex(&mut self, key: &'static str, bytes: &[u8]) {
        let (rgba, w, h) = match load_rgba(bytes) {
            Some(v) => v,
            None => {
                eprintln!("[livecard] 纹理解码失败: {key}");
                return;
            }
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&Default::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(key),
            layout: &self.sprite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        self.textures.insert(key, Tex { bind, w, h });
    }

    fn put_gradient(&mut self, key: &'static str, top: [u8; 3], bottom: [u8; 3]) {
        let mut rgba = Vec::with_capacity(64 * 4);
        for y in 0..64 {
            let t = y as f32 / 63.0;
            for c in 0..3 {
                rgba.push((top[c] as f32 * (1.0 - t) + bottom[c] as f32 * t) as u8);
            }
            rgba.push(255);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d { width: 1, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(64) },
            wgpu::Extent3d { width: 1, height: 64, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&Default::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(key),
            layout: &self.sprite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        self.textures.insert(key, Tex { bind, w: 1, h: 64 });
    }

    fn put_tex_lazy(&mut self, key: &'static str, bytes: &[u8]) {
        if !self.textures.contains_key(key) {
            self.put_tex(key, bytes);
        }
    }

    fn load_base_textures(&mut self) {
        // 启动阶段仅加载 1x64 渐变与小天气图标，大型场景贴图按需懒加载，显著提速并降低显存。
        self.put_gradient("bg_sunny", [42, 122, 196], [71, 149, 219]);
        self.put_gradient("bg_mostly_cloudy", [43, 107, 180], [72, 135, 204]);
        self.put_gradient("bg_cloudy", [97, 114, 133], [97, 114, 133]);
        self.put_gradient("bg_rain", [41, 67, 90], [87, 124, 159]);
        self.put_gradient("bg_thunder", [23, 34, 51], [47, 65, 87]);
        self.put_gradient("lightning_0_sky", [219, 232, 255], [84, 106, 139]);
        self.put_gradient("lightning_1_glow", [255; 3], [255; 3]);
        self.put_gradient("lightning_2_core", [255; 3], [255; 3]);
        self.put_gradient("bg_snow", [127, 149, 179], [89, 117, 155]);
        self.put_gradient("bg_fog", [116, 123, 133], [96, 134, 175]);
        self.put_gradient("bg_haze", [128, 128, 125], [99, 102, 114]);

        self.put_tex("ic_sunny", icon!("sunny.png"));
        self.put_tex("ic_mostlycloudy", icon!("mostlycloudy.png"));
        self.put_tex("ic_cloudy", icon!("cloudy.png"));
        self.put_tex("ic_lightrain", icon!("lightrain.png"));
        self.put_tex("ic_thunderstorms", icon!("thunderstorms.png"));
        self.put_tex("ic_snow", icon!("snow.png"));
        self.put_tex("ic_fog", icon!("fog.png"));
        self.put_tex("ic_haze", icon!("haze.png"));

        let mut data = Vec::with_capacity(4 * 64);
        for y in 0..64 {
            let t = y as f32 / 63.0;
            data.extend_from_slice(&[12u8, 28, 48, (t * t * 170.0) as u8]);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bottom_fade"),
            size: wgpu::Extent3d { width: 1, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(64) },
            wgpu::Extent3d { width: 1, height: 64, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&Default::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bottom_fade"),
            layout: &self.sprite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        self.textures.insert("bottom_fade", Tex { bind, w: 1, h: 64 });
    }

    fn ensure_scene_textures(&mut self, kind: SceneKind) {
        match kind {
            SceneKind::Sunny => {
                self.put_tex_lazy("add_sunny", hw!("add_weather_background_sunny_day.webp"));
                self.put_tex_lazy("sun_ray", hw!("weather_anim_v2_sun_ray.png"));
                self.put_tex_lazy("sun_flare", hw!("weather_anim_v2_sun_flare.png"));
            }
            SceneKind::Cloudy => {
                self.put_tex_lazy("add_mostly_cloudy", hw!("add_weather_background_mostly_cloudy_day.png"));
                self.put_tex_lazy("cloud_one", hw!("weather_anim_v2_cloud_one.png"));
                self.put_tex_lazy("cloud_two", hw!("weather_anim_v2_cloud_two.png"));
                self.put_tex_lazy("cloud_three", hw!("weather_anim_v2_cloud_three.png"));
            }
            SceneKind::Dull => {
                self.put_tex_lazy("add_cloudy", hw!("add_weather_background_cloudy_day.png"));
                self.put_tex_lazy("cloud_one", hw!("weather_anim_v2_cloud_one.png"));
                self.put_tex_lazy("cloud_two", hw!("weather_anim_v2_cloud_two.png"));
            }
            SceneKind::Rain => {
                self.put_tex_lazy("add_rain", hw!("add_weather_background_rain_day.png"));
                self.put_tex_lazy("cloud_one", hw!("weather_anim_v2_cloud_one.png"));
                self.put_tex_lazy("rain_a1", hw!("weather_anim_v2_rain_a1.png"));
                self.put_tex_lazy("rain_a2", hw!("weather_anim_v2_rain_a2.png"));
            }
            SceneKind::Thunder => {
                self.put_tex_lazy("add_rain", hw!("add_weather_background_rain_day.png"));
                self.put_tex_lazy("cloud_one", hw!("weather_anim_v2_cloud_one.png"));
                self.put_tex_lazy("cloud_two", hw!("weather_anim_v2_cloud_two.png"));
                self.put_tex_lazy("rain_a1", hw!("weather_anim_v2_rain_a1.png"));
                self.put_tex_lazy("rain_a2", hw!("weather_anim_v2_rain_a2.png"));
            }
            SceneKind::Snow => {
                self.put_tex_lazy("add_snow", hw!("add_weather_background_snow_day.png"));
                self.put_tex_lazy("snow_0", hw!("weather_anim_v2_snow_blur_0.png"));
                self.put_tex_lazy("snow_2", hw!("weather_anim_v2_snow_blur_2.png"));
                self.put_tex_lazy("snow_3", hw!("weather_anim_v2_snow_blur_3.png"));
                self.put_tex_lazy("snow_4", hw!("weather_anim_v2_snow_blur_4.png"));
                self.put_tex_lazy("snow_5", hw!("weather_anim_v2_snow_blur_5.png"));
                self.put_tex_lazy("snow_6", hw!("weather_anim_v2_snow_blur_6.png"));
                self.put_tex_lazy("snow_7", hw!("weather_anim_v2_snow_blur_7.png"));
                self.put_tex_lazy("snow_8", hw!("weather_anim_v2_snow_blur_8.png"));
                self.put_tex_lazy("snow_9", hw!("weather_anim_v2_snow_blur_9.png"));
            }
            SceneKind::Fog => {
                self.put_tex_lazy("add_fog", hw!("add_weather_background_fog_day.png"));
                self.put_tex_lazy("fog_one", hw!("weather_anim_v2_fog_one.png"));
                self.put_tex_lazy("fog_two", hw!("weather_anim_v2_fog_two.png"));
                self.put_tex_lazy("fog_three", hw!("weather_anim_v2_fog_three.png"));
            }
            SceneKind::Haze => {
                self.put_tex_lazy("add_haze", hw!("add_weather_background_haze_day.png"));
                self.put_tex_lazy("fog_one", hw!("weather_anim_v2_fog_one.png"));
                self.put_tex_lazy("fog_two", hw!("weather_anim_v2_fog_two.png"));
                self.put_tex_lazy("fog_three", hw!("weather_anim_v2_fog_three.png"));
            }
        }
    }

    fn layer_priority(key: &str) -> u8 {
        match key {
            k if k.starts_with("bg_") => 0,
            k if k.starts_with("add_") => 1,
            "sun_ray" => 2,
            "sun_flare" => 3,
            "cloud_one" | "fog_one" => 4,
            "cloud_two" | "fog_two" => 5,
            "cloud_three" | "fog_three" => 6,
            k if k.starts_with("rain_") || k.starts_with("snow_") => 7,
            "bottom_fade" => 8,
            "lightning_0_sky" => 9,
            "lightning_1_glow" => 10,
            "lightning_2_core" => 11,
            k if k.starts_with("ic_") => 12,
            _ => 7,
        }
    }

    fn render_scene(&self, scene: &Scene, view: &wgpu::TextureView, weather: Weather, data: &CardData) {
        let mut items: Vec<(&'static str, SpriteInstance)> = Vec::new();
        scene.collect(&mut items, &self.textures);

        // UI 图标属于 View 层，但放在同一张离屏纹理里，随最终圆角一起裁剪。
        let icon_key = match weather.icon() {
            "sunny" => "ic_sunny",
            "mostlycloudy" => "ic_mostlycloudy",
            "cloudy" => "ic_cloudy",
            "lightrain" => "ic_lightrain",
            "thunderstorms" => "ic_thunderstorms",
            "snow" => "ic_snow",
            "fog" => "ic_fog",
            _ => "ic_haze",
        };
        items.push((icon_key, SpriteInstance {
            rect: [378.0, 54.0, 66.0, 66.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0, 1.0, 1.0, 0.95],
            flags: [0.0, 0.0, 0.0, 0.0],
        }));
        for (i, (_, _, w)) in data.hourly.iter().enumerate() {
            let k = match w.icon() {
                "sunny" => "ic_sunny", "mostlycloudy" => "ic_mostlycloudy", "cloudy" => "ic_cloudy",
                "lightrain" => "ic_lightrain", "thunderstorms" => "ic_thunderstorms",
                "snow" => "ic_snow", "fog" => "ic_fog", _ => "ic_haze",
            };
            items.push((k, SpriteInstance {
                rect: [hourly_center(i) - 14.0, card_ui::HOURS_ICON_Y, 28.0, 28.0],
                uv: [0.0, 0.0, 1.0, 1.0],
                color: [1.0, 1.0, 1.0, 0.95],
                flags: [0.0, 0.0, 0.0, 0.0],
            }));
        }

        for (i, (_, weather, _, _, _)) in data.days.iter().enumerate() {
            let key = match weather.icon() {
                "sunny" => "ic_sunny", "mostlycloudy" => "ic_mostlycloudy", "cloudy" => "ic_cloudy",
                "lightrain" => "ic_lightrain", "thunderstorms" => "ic_thunderstorms",
                "snow" => "ic_snow", "fog" => "ic_fog", _ => "ic_haze",
            };
            items.push((key, SpriteInstance {
                rect: [96.0, card_ui::DAYS_Y + i as f32 * card_ui::DAY_STEP, 24.0, 24.0],
                uv: [0.0, 0.0, 1.0, 1.0], color: [1.0, 1.0, 1.0, 0.95], flags: [0.0; 4],
            }));
        }

        // 按纹理分组并按显式图层优先级排序，复用单一 GPU 实例缓冲避免每帧建毁缓冲。
        let mut groups: HashMap<&'static str, Vec<SpriteInstance>> = HashMap::new();
        for (k, v) in items {
            groups.entry(k).or_default().push(v);
        }
        let mut order: Vec<&'static str> = groups.keys().copied().collect();
        order.sort_by_key(|k| (Self::layer_priority(k), *k));

        let mut packed: Vec<SpriteInstance> = Vec::new();
        let mut draws: Vec<(&'static str, std::ops::Range<u32>)> = Vec::new();
        for k in order {
            if !self.textures.contains_key(k) {
                continue;
            }
            if let Some(g) = groups.get(k) {
                let start = packed.len() as u32;
                packed.extend_from_slice(g);
                let end = packed.len() as u32;
                draws.push((k, start..end));
            }
        }
        if packed.is_empty() {
            return;
        }
        {
            let mut slot = self.sprite_buf.borrow_mut();
            if packed.len() > slot.1 {
                let new_cap = packed.len().next_power_of_two();
                slot.0 = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sprites-reusable"),
                    size: (new_cap * std::mem::size_of::<SpriteInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                slot.1 = new_cap;
            }
            self.queue.write_buffer(&slot.0, 0, bytemuck::cast_slice(&packed));
        }

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("scene") });
        {
            let slot = self.sprite_buf.borrow();
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.sprite_pipeline);
            pass.set_bind_group(1, &self.uniform_bind, &[]);
            pass.set_vertex_buffer(0, slot.0.slice(..));
            for (k, range) in draws {
                pass.set_bind_group(0, &self.textures[k].bind, &[]);
                pass.draw(0..6, range);
            }
        }
        self.queue.submit(std::iter::once(enc.finish()));
    }

    fn resize_composed(&mut self, size: PhysicalSize<u32>, format: wgpu::TextureFormat) {
        if self.composed_size == size { return; }
        self.composed = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("composed-ui"),
            size: wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }).create_view(&Default::default());
        self.clip_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clip-composed-ui"),
            layout: &self.comp_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.composed) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.composed) },
            ],
        });
        self.composed_size = size;
    }

    fn composite(&self, target: &wgpu::TextureView, t: f32, clip: bool) {
        self.queue.write_buffer(&self.mix_buf, 0, bytemuck::cast_slice(&[t]));
        // off_a = 旧场景，off_b = 新场景；t=1 时只显示新场景。
        let bind = if clip { &self.clip_bind } else { &self.comp_bind_a };
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("composite") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.comp_pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.set_bind_group(1, if clip { &self.clip_uniform_bind } else { &self.uniform_bind }, &[]);
            pass.set_bind_group(2, &self.mix_bind, &[]);
            pass.draw(0..6, 0..1);
        }
        self.queue.submit(std::iter::once(enc.finish()));
    }

    pub(crate) fn read_texture_raw(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
        let size = texture.size();
        if size.width == 0 || size.height == 0 {
            return Err("纹理尺寸为零".into());
        }
        let row_bytes = size.width * 4;
        let padded_row = row_bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback-pixels"),
            size: (padded_row * size.height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_row), rows_per_image: Some(size.height) },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| { let _ = sender.send(result); });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(5)),
            })
            .map_err(|e| format!("GPU 回读轮询失败：{e:?}"))?;
        receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| format!("GPU 映射回调超时：{e}"))?
            .map_err(|e| format!("GPU 映射失败：{e:?}"))?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| format!("读取映射内存失败：{e:?}"))?;
        let mut pixels = Vec::with_capacity((row_bytes * size.height) as usize);
        for row in mapped.chunks_exact(padded_row as usize) {
            pixels.extend_from_slice(&row[..row_bytes as usize]);
        }
        Ok(pixels)
    }

    fn read_texture(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
        let mut rgba = self.read_texture_raw(texture)?;
        if matches!(texture.format(), wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb) {
            for pixel in rgba.chunks_exact_mut(4) { pixel.swap(0, 2); }
        }
        Ok(rgba)
    }

    fn verify_rounding(&self, texture: &wgpu::Texture) {
        let size = texture.size();
        let rgba = self.read_texture(texture).expect("读取圆角验证帧");
        for (x, y) in [(0, 0), (size.width - 1, 0), (0, size.height - 1), (size.width - 1, size.height - 1)] {
            let index = ((y * size.width + x) * 4) as usize;
            assert_eq!(&rgba[index..index + 4], &[0, 0, 0, 0], "圆角透明像素有残留颜色");
        }
        let center = ((size.height / 2 * size.width + size.width / 2) * 4) as usize;
        assert_eq!(rgba[center + 3], 255, "卡片内部应不透明");
        for pixel in rgba.chunks_exact(4).filter(|p| p[3] == 0) {
            assert_eq!(&pixel[..3], &[0, 0, 0], "透明区域存在白色 RGB");
        }
        image::save_buffer("verified-widget.png", &rgba, size.width, size.height, image::ColorType::Rgba8).expect("保存验证图");
        println!("圆角像素验证通过：四角 RGBA=0，透明像素无白色残留，{}x{}", size.width, size.height);
    }
}

// ---------------------------------------------------------------------------
// egui UI（对应 Android View 层）
// ---------------------------------------------------------------------------

fn ui(ctx: &egui::Context, weather: Weather, data: &CardData) -> card_ui::CardAction {
    card_ui::show(ctx, weather, data)
}

// ---------------------------------------------------------------------------
// 应用
// ---------------------------------------------------------------------------

enum AppEvent {
    Show,
    OpenPrecipitation,
    RetryWeather,
    Menu(MenuEvent),
    Tray(TrayIconEvent),
    VerifyVisibility(bool),
    VerificationDone,
    VerifyScene { weather: Weather, demo: bool },
    ScenesVerificationDone,
    WeatherResult { request_id: u64, result: Result<Box<weather_data::Snapshot>, String> },
    LocationResult { request_id: u64, result: Result<weather_data::Location, String> },
    SettingsAction(location_ui::Action),
}

fn shared_fonts() -> FontDefinitions {
    static FONTS: std::sync::OnceLock<FontDefinitions> = std::sync::OnceLock::new();
    FONTS
        .get_or_init(|| {
            // 全进程只读一次系统 CJK 字体，通过 FontDefinitions 内部的 Arc<FontData> 共享给所有窗口与卡片。
            let mut fonts = FontDefinitions::default();
            if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/msyh.ttc")
                .or_else(|_| std::fs::read("C:/Windows/Fonts/Deng.ttf"))
            {
                fonts.font_data.insert("cjk".into(), Arc::new(FontData::from_owned(bytes)));
                fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "cjk".into());
                fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "cjk".into());
            }
            let fallback = fonts.families[&FontFamily::Proportional].clone();
            fonts.families.insert(FontFamily::Name("cjkbold".into()), fallback);
            if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/msyhbd.ttc")
                .or_else(|_| std::fs::read("C:/Windows/Fonts/Dengb.ttf"))
            {
                fonts.font_data.insert("cjkbold".into(), Arc::new(FontData::from_owned(bytes)));
                fonts.families.entry(FontFamily::Name("cjkbold".into())).or_default().insert(0, "cjkbold".into());
            }
            fonts
        })
        .clone()
}

fn create_egui_context() -> egui::Context {
    let egui_ctx = egui::Context::default();
    egui_ctx.set_theme(egui::ThemePreference::Dark);
    egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
    egui_ctx.set_fonts(shared_fonts());
    egui_ctx
}

struct AppOptions {
    demo: bool,
    weather: Weather,
    no_egui: bool,
    inspect_window: bool,
    verify_desktop: bool,
    verify_tray: bool,
    verify_rounding: bool,
    verify_scenes: bool,
    verify_thunder: bool,
    real_mode: bool,
    verify_real: bool,
    open_settings: bool,
    verify_cards: bool,
    verify_manager: bool,
    verify_countdowns: bool,
    verify_settings: bool,
    verify_precipitation: bool,
    open_precipitation: bool,
}

struct App {
    business: business::Store,
    manager: business_ui::Manager,
    // 窗口与渲染目标声明在 gpu/instance 之前，保证 Drop 时先释放 Surface/Renderer 再释放 Device/Instance。
    manager_window: Option<settings_window::SettingsWindow>,
    settings_window: Option<settings_window::SettingsWindow>,
    precipitation_window: Option<settings_window::SettingsWindow>,
    #[cfg(windows)]
    card_windows: HashMap<&'static str, business_window::CardWindow>,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    desktop_output: Option<wgpu::Texture>,
    gpu: Option<Gpu>,
    adapter: Option<wgpu::Adapter>,
    instance: Option<wgpu::Instance>,
    center_item: Option<MenuItem>,
    card_items: Vec<(&'static str, CheckMenuItem)>,
    business_applied: u64,
    #[cfg(windows)]
    desktop: Option<desktop::DesktopHost>,
    #[cfg(windows)]
    desktop_bitmap: Option<desktop::LayeredBitmap>,
    #[cfg(windows)]
    next_desktop_check: std::time::Instant,
    #[cfg(windows)]
    pending_position: Option<(PhysicalPosition<i32>, std::time::Instant)>,
    #[cfg(windows)]
    desktop_verification: Option<(PhysicalPosition<i32>, PhysicalPosition<i32>, std::time::Instant)>,
    egui_ctx: egui::Context,
    egui_state: Option<EguiWinitState>,
    scene: Option<Scene>,
    prev_scene: Option<Scene>,
    weather: Weather,
    prev_weather: Weather,
    prev_data: CardData,
    fade: f32,
    data: CardData,
    last_frame: std::time::Instant,
    demo: bool,
    demo_index: usize,
    demo_t: f32,
    tray: Option<TrayIcon>,
    show_item: Option<MenuItem>,
    hide_item: Option<MenuItem>,
    quit_item: Option<MenuItem>,
    weather_items: Vec<CheckMenuItem>,
    cycle_item: Option<CheckMenuItem>,
    real_item: Option<CheckMenuItem>,
    autostart_item: Option<CheckMenuItem>,
    autostart_enabled: bool,
    refresh_item: Option<MenuItem>,
    location_item: Option<MenuItem>,
    settings: weather_data::Settings,
    location_dialog: location_ui::LocationDialog,
    simulating: bool,
    weather_request_id: u64,
    location_request_id: u64,
    fetching: bool,
    last_qweather_request: Option<std::time::Instant>,
    next_refresh: std::time::Instant,
    last_real: Option<weather_data::Snapshot>,
    cached: bool,
    last_weather_error: String,
    notifications: notifications::Engine,
    next_notification_check: std::time::Instant,
    verify_real: bool,
    verify_cards: bool,
    verify_manager: bool,
    verify_countdowns: bool,
    verify_settings: bool,
    verify_precipitation: bool,
    open_precipitation_on_start: bool,
    fatal_exit: bool,
    visible: bool,
    no_egui: bool,
    inspect_window: bool,
    verify_desktop: bool,
    verify_desktop_screen: bool,
    verify_tray: bool,
    verify_rounding: bool,
    verify_scenes: bool,
    verify_thunder: bool,
    thunder_verification_stage: usize,
    thunder_baseline: Vec<u8>,
    verified_scenes: usize,
    scene_verified_frames: u64,
    verified_steps: usize,
    verified_frames: u64,
    frames: u64,
    proxy: winit::event_loop::EventLoopProxy<AppEvent>,
    menu_handler: tray_icon::menu::MenuEventHandler,
}

impl App {
    fn new(
        opts: AppOptions,
        proxy: winit::event_loop::EventLoopProxy<AppEvent>,
        menu_handler: tray_icon::menu::MenuEventHandler,
    ) -> Self {
        let mut weather = opts.weather;
        let egui_ctx = create_egui_context();
        let (settings, settings_error) = weather_data::load_settings();
        let city = settings.location.as_ref().map(|l| l.place.clone()).unwrap_or("请设置位置".into());
        let mut location_dialog = location_ui::LocationDialog::default();
        if opts.open_settings || (opts.real_mode && settings.location.is_none()) {
            location_dialog.show_settings(&settings);
            location_dialog.message = settings_error.unwrap_or_default();
        }
        let cached_snapshot = if opts.real_mode && !opts.verify_real { weather_cache::load(&settings) } else { None };
        let cached = cached_snapshot.is_some();
        let data = if let Some(snapshot) = &cached_snapshot {
            weather = snapshot.weather;
            snapshot.data.clone()
        } else if opts.real_mode { empty_card(city, "正在获取真实天气…") } else { card_data(weather) };
        let verify_business = opts.verify_manager || opts.verify_cards || opts.verify_countdowns;
        let mut business = if verify_business {
            business::Store::open(&std::env::temp_dir().join(format!("livecard-verify-{}.sqlite3", business::id()))).expect("验证数据库")
        } else {
            business::Store::load()
        };
        theme_palette::refresh_system();
        let verification_theme = if ui_feedback::is_verify_mode() {
            std::env::args().find_map(|arg| arg.strip_prefix("--theme=").and_then(theme_palette::Theme::from_name))
        } else { None };
        theme_palette::set(verification_theme.unwrap_or(business.data.preferences.theme));
        ui_feedback::configure(&business.data.preferences);
        if let Some(theme) = verification_theme { business.data.preferences.theme = theme; }
        let mut manager = business_ui::Manager::default();
        if verify_business {
            business.mutate(|d| {
                d.add_task("预约年度体检".into(), Some(chrono::Local::now().date_naive()), None);
                d.add_task("读完《原子习惯》第三章".into(), None, None);
                let task = d.add_task("整理本周购物清单".into(), None, None);
                d.complete_task(&task);
                let now = business::now();
                let id = business::id();
                d.goals.push(business::Goal { id: id.clone(), title: "旅行基金".into(), target: 800000, due: None, created: now - 86400 * 30, updated: now, attained: None, completed: None, archived: false, version: 1, deleted: false });
                d.entries.push(business::Entry { id: business::id(), goal: id, amount: 480000, deposit: true, at: now, created: now, updated: now, note: "本月结余".into(), version: 1, deleted: false });
                let today = chrono::Local::now().date_naive();
                for (title, target, category, pinned, color) in [("下一次旅行", today + chrono::Duration::days(30), "生活", true, 0), ("加入公司", today - chrono::Duration::days(365), "工作", false, 1)] {
                    d.countdowns.push(countdown::Countdown { id: business::id(), title: title.into(), target, lunar: None, holiday: None, category: category.into(), pinned, repeat: countdown::Repeat::None, end: None, time: None, include_today: false, color, created: now, updated: now, version: 1, deleted: false });
                }
                let lunar = countdown::LunarDate { year: 2024, month: 1, day: 1, leap: false };
                d.countdowns.push(countdown::Countdown { id: business::id(), title: "春节".into(), target: lunar.solar().unwrap(), lunar: Some(lunar), holiday: None, category: "生活".into(), pinned: false, repeat: countdown::Repeat::Yearly, end: None, time: None, include_today: false, color: 2, created: now, updated: now, version: 1, deleted: false });
                d.notes.push(business::Note { id: business::id(), title: "本周灵感".into(), content: "把桌面卡片按用途分列排布。".into(), pinned: true, color: 0, created: now, updated: now, version: 1, deleted: false });
                d.habits.push(business::Habit { id: business::id(), title: "每日阅读 20 分钟".into(), color: 1, target_days: 7, archived: false, created: now, updated: now, version: 1, deleted: false });
            });
        }
        if std::env::args().any(|a| a == "--manager") || opts.verify_manager {
            manager.go(business_ui::Page::Tasks);
            location_dialog.show_settings(&settings);
        } else if location_dialog.open && !opts.verify_settings {
            manager.go(business_ui::Page::Weather);
        }
        if std::env::args().any(|a| a == "--countdowns") || opts.verify_countdowns {
            manager.go(business_ui::Page::Countdowns);
            location_dialog.show_settings(&settings);
        }
        if std::env::args().any(|a| a == "--timer") {
            manager.go(business_ui::Page::Timer);
            location_dialog.show_settings(&settings);
        }
        if std::env::args().any(|a| a == "--calendar") {
            manager.go(business_ui::Page::Calendar);
            location_dialog.show_settings(&settings);
        }
        if opts.verify_cards {
            if let Some(month) = std::env::args().find_map(|arg| {
                arg.strip_prefix("--calendar-month=")
                    .and_then(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
            }) {
                manager.calendar.select(month);
            }
            if let Some(size) = std::env::args().find_map(|arg| {
                match arg.strip_prefix("--calendar-size=")? {
                    "compact" => Some(cards::CardSizePreset::Compact),
                    "standard" => Some(cards::CardSizePreset::Standard),
                    "tall" => Some(cards::CardSizePreset::Tall),
                    _ => None,
                }
            }) {
                let mut placement = business.data.preferences.placement(cards::CARD_CALENDAR);
                placement.size = size;
                business.data.preferences.set_placement(cards::CARD_CALENDAR, placement);
            }
        }
        let visible = business.data.preferences.card_visible(cards::CARD_WEATHER);
        Self {
            business,
            manager,
            manager_window: None,
            settings_window: None,
            precipitation_window: None,
            #[cfg(windows)]
            card_windows: HashMap::new(),
            window: None,
            surface: None,
            config: None,
            desktop_output: None,
            gpu: None,
            adapter: None,
            instance: None,
            center_item: None,
            card_items: Vec::new(),
            business_applied: u64::MAX,
            #[cfg(windows)]
            desktop: None,
            #[cfg(windows)]
            desktop_bitmap: None,
            #[cfg(windows)]
            next_desktop_check: std::time::Instant::now(),
            #[cfg(windows)]
            pending_position: None,
            #[cfg(windows)]
            desktop_verification: None,
            egui_ctx,
            egui_state: None,
            scene: None,
            prev_scene: None,
            weather,
            prev_weather: weather,
            prev_data: data.clone(),
            fade: 1.0,
            data,
            last_frame: std::time::Instant::now(),
            demo: opts.demo,
            demo_index: DEMO.iter().position(|w| *w == weather).unwrap_or(0),
            demo_t: 0.0,
            tray: None,
            show_item: None,
            hide_item: None,
            quit_item: None,
            weather_items: Vec::new(),
            cycle_item: None,
            real_item: None,
            autostart_item: None,
            autostart_enabled: autostart::is_enabled().unwrap_or_else(|error| { eprintln!("{error}"); false }),
            refresh_item: None,
            location_item: None,
            settings,
            location_dialog,
            simulating: !opts.real_mode,
            weather_request_id: 0,
            location_request_id: 0,
            fetching: false,
            last_qweather_request: None,
            next_refresh: std::time::Instant::now(),
            last_real: cached_snapshot,
            cached,
            last_weather_error: String::new(),
            notifications: notifications::Engine::load(),
            next_notification_check: std::time::Instant::now(),
            verify_real: opts.verify_real,
            verify_cards: opts.verify_cards,
            verify_manager: opts.verify_manager,
            verify_countdowns: opts.verify_countdowns,
            verify_settings: opts.verify_settings,
            verify_precipitation: opts.verify_precipitation,
            open_precipitation_on_start: opts.open_precipitation,
            fatal_exit: false,
            visible,
            no_egui: opts.no_egui,
            inspect_window: opts.inspect_window,
            verify_desktop: opts.verify_desktop,
            verify_desktop_screen: std::env::args().any(|arg| arg == "--verify-desktop-screen"),
            verify_tray: opts.verify_tray,
            verify_rounding: opts.verify_rounding,
            verify_scenes: opts.verify_scenes,
            verify_thunder: opts.verify_thunder,
            thunder_verification_stage: 0,
            thunder_baseline: Vec::new(),
            verified_scenes: 0,
            scene_verified_frames: 0,
            verified_steps: 0,
            verified_frames: 0,
            frames: 0,
            proxy,
            menu_handler,
        }
    }

    fn switch(&mut self, w: Weather) {
        if w == self.weather {
            return;
        }
        let Some(gpu) = &mut self.gpu else { return };
        gpu.ensure_scene_textures(w.scene());
        self.prev_scene = self.scene.take();
        self.prev_weather = self.weather;
        self.prev_data = self.data.clone();
        self.weather = w;
        self.scene = Some(Scene::new(w.scene(), &gpu.textures));
        if self.simulating {
            self.data = card_data(w);
        }
        self.fade = 0.0;
        self.refresh_tray();
    }

    fn refresh_tray(&self) {
        for (index, item) in self.weather_items.iter().enumerate() {
            item.set_checked(self.simulating && DEMO[index] == self.weather);
        }
        if let Some(item) = &self.cycle_item { item.set_checked(self.demo); }
        if let Some(item) = &self.real_item { item.set_checked(!self.simulating); }
        if let Some(item) = &self.autostart_item { item.set_checked(self.autostart_enabled); }
        if let Some(item) = &self.refresh_item { item.set_enabled(!self.fetching); }
        if let Some(tray) = &self.tray {
            let _ = tray.set_icon(brand_tray_icon());
            let tooltip = if self.simulating { format!("模拟天气 · {}", self.weather.label()) } else {
                let description = self.last_real.as_ref().map(|s| s.description.as_str()).unwrap_or("");
                format!("{} · {} {}\n{}\n{}", self.data.city, self.data.summary, temperature(self.data.temp), self.data.status, description)
            };
            let _ = tray.set_tooltip(Some(tooltip));
        }
    }

    fn select_weather(&mut self, index: usize) {
        self.simulating = true;
        self.demo = false;
        self.demo_index = index;
        self.demo_t = 0.0;
        self.switch(DEMO[index]);
        self.data = card_data(DEMO[index]);
        self.refresh_tray();
        self.set_visible(true);
    }

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        if !self.verify_tray
            && !self.verify_scenes
            && self.business.data.preferences.card_visible(cards::CARD_WEATHER) != visible
        {
            self.business.mutate_background(|d| {
                d.preferences.set_card_visible(cards::CARD_WEATHER, visible);
            });
            self.business_applied = self.business.revision;
        }
        for (card_id, item) in &self.card_items {
            if *card_id == cards::CARD_WEATHER {
                item.set_checked(visible);
            }
        }
        if let Some(w) = &self.window {
            if visible {
                w.set_visible(true);
                #[cfg(windows)]
                if let Some(desktop) = &self.desktop {
                    desktop.show_above_icons(w);
                } else { w.set_minimized(false); w.focus_window(); }
                #[cfg(not(windows))]
                { w.set_minimized(false); w.focus_window(); }
                self.last_frame = std::time::Instant::now();
                w.request_redraw();
            } else {
                w.set_visible(false);
            }
        }
    }

    fn open_location_settings(&mut self) {
        if !self.verify_settings {
            self.manager.go(business_ui::Page::Weather);
            if !self.location_dialog.open { self.location_dialog.show_settings(&self.settings); }
            self.location_dialog.message = self.last_weather_error.clone();
            if let Some(w) = &self.manager_window {
                w.window.set_minimized(false);
                w.window.set_visible(true);
                w.window.focus_window();
                w.window.request_redraw();
            }
            return;
        }
        if let Some(settings) = &self.settings_window {
            settings.window.set_minimized(false);
            settings.window.set_visible(true);
            settings.window.focus_window();
            settings.window.request_redraw();
            return;
        }
        self.location_request_id += 1;
        self.location_dialog.show_settings(&self.settings);
        self.location_dialog.message = self.last_weather_error.clone();
    }

    fn precipitation_details(&self) -> precipitation_ui::Details {
        let now = chrono::Utc::now().timestamp();
        let mut details = precipitation_ui::Details::new(&self.data, self.last_real.as_ref(), self.simulating, now);
        if self.verify_precipitation {
            let case = std::env::args().find_map(|arg| arg.strip_prefix("--detail-case=").map(str::to_owned)).unwrap_or_else(|| "rain".into());
            details = precipitation_ui::Details::new(&card_data(if case == "snow" { Weather::Snow } else { Weather::Rain }), None, true, now);
            if case == "dry" { details.forecast.as_mut().unwrap().values.fill(0.0); }
            if case == "missing" { details.forecast = None; details.fallback = "分钟级预报暂不可用".into(); }
            if case == "expired" { details.forecast.as_mut().unwrap().epoch -= 8000; }
            if case == "five-minute" {
                let forecast = details.forecast.as_mut().unwrap();
                forecast.step_seconds = 300;
                forecast.per_step_mm = true;
                forecast.values = (0..24).map(|i| if (16..22).contains(&i) { 0.2 } else { 0.0 }).collect();
                details.source = "和风天气".into();
            }
        }
        details
    }

    fn open_precipitation(&mut self, el: &ActiveEventLoop) {
        if let Some(window) = &self.precipitation_window {
            window.window.set_minimized(false); window.window.set_visible(true); window.window.focus_window(); window.window.request_redraw(); return;
        }
        if let (Some(instance), Some(adapter), Some(gpu)) = (&self.instance, &self.adapter, &self.gpu) {
            match settings_window::SettingsWindow::new_detail(el, instance, adapter, &gpu.device) {
                Ok(window) => { self.precipitation_window = Some(window); eprintln!("[precipitation] 已打开独立降水详情窗口"); },
                Err(error) => { eprintln!("[precipitation] {error}"); self.data.status = "打开降水详情失败".into(); },
            }
        }
    }

    fn close_location_settings(&mut self) {
        if let Some(settings) = &self.settings_window { eprintln!("[settings] closed after {} frames; widget continues", settings.frames); }
        self.location_dialog.open = false;
        self.location_dialog.locating = false;
        self.location_request_id += 1;
        self.settings_window = None;
    }

    fn sync_settings_window(&mut self, el: &ActiveEventLoop) {
        if self.manager.open {
            if self.manager_window.is_none(){
                if !self.location_dialog.open{self.location_dialog.show_settings(&self.settings);}
                if let (Some(instance),Some(adapter),Some(gpu))=(&self.instance,&self.adapter,&self.gpu){
                    match settings_window::SettingsWindow::new_manager(el,instance,adapter,&gpu.device){Ok(w)=>self.manager_window=Some(w),Err(e)=>{self.manager.message=e;self.manager.open=false;}}
                }
            }
            return;
        }
        if self.manager_window.is_some(){self.manager_window=None;self.location_dialog.open=false;}
        if !self.location_dialog.open {
            if self.settings_window.is_some() { self.close_location_settings(); }
        } else if self.settings_window.is_none()
            && let (Some(instance), Some(adapter), Some(gpu)) = (&self.instance, &self.adapter, &self.gpu)
        {
            match settings_window::SettingsWindow::new(el, instance, adapter, &gpu.device) {
                Ok(window) => self.settings_window = Some(window),
                Err(error) => { eprintln!("{error}"); self.data.status = error; self.location_dialog.open = false; }
            }
        }
    }

    fn sync_autostart(&mut self) {
        match autostart::is_enabled() {
            Ok(enabled) => self.autostart_enabled = enabled,
            Err(error) => eprintln!("{error}"),
        }
        if let Some(item) = &self.autostart_item { item.set_checked(self.autostart_enabled); }
    }

    fn toggle_autostart(&mut self) {
        let result = autostart::is_enabled().and_then(|enabled| autostart::set_enabled(!enabled));
        if let Err(error) = result {
            eprintln!("{error}");
            self.data.status = "开机启动设置失败，请重试".into();
        }
        self.sync_autostart();
        if let Some(window) = &self.window { window.request_redraw(); }
    }

    fn use_real_weather(&mut self) {
        self.simulating = false;
        self.demo = false;
        if let Some(snapshot) = self.last_real.clone() {
            self.switch(snapshot.weather);
            self.data = snapshot.data;
        } else {
            self.switch(Weather::Dull);
            let city = self.settings.location.as_ref().map(|l| l.place.clone()).unwrap_or("请设置位置".into());
            self.data = empty_card(city, "正在获取真实天气…");
        }
        self.request_weather(false);
        self.refresh_tray();
        self.set_visible(true);
    }

    fn request_weather(&mut self, locate_first: bool) {
        if self.fetching {
            self.data.status = "正在更新，请稍候…".into();
            self.refresh_tray();
            if let Some(window) = &self.window { window.request_redraw(); }
            return;
        }

        if let Err(error) = self.settings.validate_weather() {
            self.data.status = "右键托盘 → 位置设置".into();
            self.open_location_settings();
            self.location_dialog.message = error;
            self.next_refresh = std::time::Instant::now() + std::time::Duration::from_secs(60);
            return;
        }
        if self.settings.provider == qweather::WeatherProvider::QWeather {
            let now = std::time::Instant::now();
            if let Some(remaining) = qweather::cooldown_remaining(self.last_qweather_request, now) {
                self.data.status = format!("约{}分钟后可刷新", remaining.div_ceil(60));
                self.next_refresh = self.last_qweather_request.unwrap() + std::time::Duration::from_secs(300);
                self.refresh_tray();
                if let Some(window) = &self.window { window.request_redraw(); }
                return;
            }
        }
        self.weather_request_id += 1;
        let request_id = self.weather_request_id;
        let settings = self.settings.clone();
        let proxy = self.proxy.clone();
        self.fetching = true;
        if !self.simulating {
            self.data.status = if self.cached { "正在更新 · 显示缓存天气".into() } else if self.last_real.is_some() { "正在更新 · 保留上次天气".into() } else { "正在获取真实天气…".into() };
        }
        self.next_refresh = std::time::Instant::now() + std::time::Duration::from_secs(settings.refresh_seconds());
        self.refresh_tray();
        std::thread::spawn(move || {
            let result = (|| {
                let location = if locate_first && settings.network_location { weather_data::locate()? } else { settings.location.clone().ok_or("尚未设置位置")? };
                weather_data::fetch(&location, &settings).map(Box::new)
            })();
            let _ = proxy.send_event(AppEvent::WeatherResult { request_id, result });
        });
    }

    fn handle_settings_action(&mut self, action: location_ui::Action) {
        match action {
            location_ui::Action::SaveNotifications(config) => {
                if let Err(e) = config.validate() {
                    self.location_dialog.notification_feedback = Some(Err(e));
                    if let Some(w) = &self.manager_window { w.window.request_redraw(); }
                    return;
                }
                let mut settings = self.settings.clone();
                settings.notifications = config.clone();
                if let Err(e) = weather_data::save_notifications_settings(&settings) {
                    self.location_dialog.notification_feedback = Some(Err(e));
                    if let Some(w) = &self.manager_window { w.window.request_redraw(); }
                    return;
                }
                self.settings = settings;
                self.location_dialog.sync_saved_notifications(&config);
                self.manager.inform("天气通知设置已保存".into());
                self.next_notification_check = std::time::Instant::now();
                if let Some(w) = &self.manager_window { w.window.request_redraw(); }
                if let Some(w) = &self.settings_window { w.window.request_redraw(); }
            }
            location_ui::Action::TestNotification => {
                self.location_dialog.notification_feedback = Some(match notifications::send("LiveCard · 测试通知", "通知已连接。以后雨雪临近时会在这里提醒你，点击可显示桌面卡片。", "test") {
                    Ok(()) => Ok("测试已提交。若未弹出，请检查 Windows 通知设置。".into()),
                    Err(error) => { eprintln!("[notifications] {error}"); Err(error) },
                });
                if let Some(settings) = &self.settings_window { settings.window.request_redraw(); }
                if let Some(manager) = &self.manager_window { manager.window.request_redraw(); }
            }
            location_ui::Action::Locate => {
                self.location_request_id += 1;
                let request_id = self.location_request_id;
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let _ = proxy.send_event(AppEvent::LocationResult { request_id, result: weather_data::locate() });
                });
            }
            location_ui::Action::Save(settings) => {
                if let Err(error) = settings.validate_weather() { self.location_dialog.message = error; return; }
                if let Err(error) = weather_data::save_settings(&settings) { self.location_dialog.message = error; return; }
                self.settings = settings;
                self.location_dialog.open = false;
                self.location_request_id += 1;
                self.weather_request_id += 1;
                self.fetching = false;
                self.last_real = None;
                self.cached = false;
                self.last_weather_error.clear();
                self.last_qweather_request = None;
                self.next_notification_check = std::time::Instant::now();
                self.use_real_weather();
                if self.manager.open {
                    self.location_dialog.show_settings(&self.settings);
                    self.manager.inform("天气设置已保存并更新".into());
                }
            }
        }
    }

    fn check_notifications(&mut self) {
        if self.simulating || self.cached || !self.settings.notifications.enabled || ui_feedback::is_verify_mode() { return; }
        let Some(snapshot) = &self.last_real else { return; };
        let now = chrono::Utc::now().timestamp();
        for notice in self.notifications.candidates(&self.settings, snapshot, now) {
            eprintln!("[notifications] {}", notice.title);
            notifications::send_async(
                notice.title.clone(),
                notice.body.clone(),
                notice.kind.clone(),
                "weather",
                "LiveCard · 天气提醒",
            );
            if let Err(error) = self.notifications.delivered(&notice, now) {
                eprintln!("[notifications] 保存去重记录失败：{error}");
            }
        }
        if let Err(error) = self.notifications.persist_if_dirty() {
            eprintln!("[notifications] 保存通知记录失败：{error}");
        }
    }

    fn sync_business_windows(&mut self, el: &ActiveEventLoop, shared_host: Option<desktop::DesktopHost>) {
        let verifying = ui_feedback::is_verify_mode();
        if verifying && !(self.verify_manager || self.verify_cards || self.verify_countdowns) {
            return;
        }
        if self.business_applied != self.business.revision {
            let weather_visible = self.business.data.preferences.card_visible(cards::CARD_WEATHER);
            if self.visible != weather_visible {
                self.set_visible(weather_visible);
            }
            for (card_id, item) in &self.card_items {
                item.set_checked(self.business.data.preferences.card_visible(card_id));
            }
            if let Some(w) = &self.manager_window {
                w.window.request_redraw();
            }
            self.business_applied = self.business.revision;
        }
        #[cfg(windows)]
        if self.manager.reset_weather_position {
            self.manager.reset_weather_position = false;
            self.reset_weather_window_position(el);
        }
        #[cfg(windows)]
        {
            if let Some(gpu) = &self.gpu {
                for desc in cards::business_cards() {
                    let visible = self.business.data.preferences.card_visible(desc.id);
                    if !visible {
                        // 隐藏卡片释放 HWND、纹理与 GDI 位图，显著降低常驻内存。
                        if let Some(mut old) = self.card_windows.remove(desc.id) {
                            old.flush(&mut self.business);
                        }
                        continue;
                    }
                    if !self.card_windows.contains_key(desc.id) {
                        match business_window::CardWindow::new(
                            el,
                            gpu,
                            desc.id,
                            &self.business,
                            self.inspect_window,
                            shared_host.or(self.desktop),
                        ) {
                            Ok(w) => {
                                self.card_windows.insert(desc.id, w);
                            }
                            Err(e) => {
                                self.business.error = e;
                            }
                        }
                    }
                    if let Some(w) = self.card_windows.get_mut(desc.id) {
                        w.sync(el, gpu, &mut self.business, shared_host);
                        let card_animating = w.animating(&self.manager);
                        if card_animating {
                            self.manager.keep_alive(0.3);
                        }
                        let interval_ms = if card_animating {
                            16
                        } else if verifying {
                            500
                        } else {
                            w.refresh_ms(&self.business)
                        };
                        if w.visible
                            && (w.last_frame.elapsed() >= std::time::Duration::from_millis(interval_ms)
                                || w.last_frame.elapsed() >= w.repaint_after)
                        {
                            w.window.request_redraw();
                        }
                    }
                }
            }
            if self.verify_cards
                && [cards::CARD_TODO, cards::CARD_SAVINGS, cards::CARD_COUNTDOWN, cards::CARD_TIMER, cards::CARD_CALENDAR]
                    .into_iter()
                    .all(|id| self.card_windows.get(id).is_some_and(|w| w.verified))
            {
                el.exit();
            }
        }
    }

    #[cfg(windows)]
    fn reset_weather_window_position(&mut self, el: &ActiveEventLoop) {
        let (work_origin, work_size) = desktop::primary_work_area()
            .map(|(x, y, w, h)| ((x, y), (w, h)))
            .or_else(|| {
                el.primary_monitor()
                    .or_else(|| el.available_monitors().next())
                    .map(|m| ((m.position().x, m.position().y), (m.size().width, m.size().height)))
            })
            .unwrap_or(((0, 0), (1920, 1040)));
        let (x, y) = cards::default_card_position(
            cards::CARD_WEATHER,
            (WIDGET_WIDTH, WIDGET_HEIGHT),
            work_origin,
            work_size,
        );
        let pos = PhysicalPosition::new(x, y);
        if let Some(window) = &self.window {
            if let Some(host) = &self.desktop {
                host.set_position(window, pos);
            } else {
                window.set_outer_position(pos);
            }
        }
        self.pending_position = None;
        let _ = desktop::save_position(pos);
    }

    fn check_timer_notifications(&mut self) {
        let now = business::now();
        let timer = &self.business.data.timer;
        if !timer.deadline.is_some_and(|d| d <= now) {
            return;
        }
        let timer = timer.clone();
        if !self.business.mutate_background(|d| { d.timer.finish_if_due(now); }) {
            return;
        }
        self.manager.message = format!("{} 分钟倒计时结束", timer.duration / 60);
        if ui_feedback::is_verify_mode() {
            return;
        }
        if timer.notify {
            notifications::send_async(
                "LiveCard · 倒计时结束".into(),
                format!("{} 分钟已到，休息一下或开始下一件事吧。", timer.duration / 60),
                "timer".into(), "timer", "LiveCard · 倒计时",
            );
        }
        ui_feedback::play(ui_feedback::SoundCue::TimerFinished, timer.sound, timer.volume);
    }

    fn check_task_notifications(&mut self) {
        use chrono::Timelike;
        // 待办提醒独立于天气通知总开关，但仍共同遵守安静时段设置。
        if ui_feedback::is_verify_mode() || !self.business.data.preferences.todo_notify {
            return;
        }
        let config = &self.settings.notifications;
        let hour = chrono::Local::now().hour();
        if config.quiet && config.quiet_start != config.quiet_end {
            let start = config.quiet_start as u32;
            let end = config.quiet_end as u32;
            if if start < end { (start..end).contains(&hour) } else { hour >= start || hour < end } {
                return;
            }
        }
        let now = business::now();
        let candidates: Vec<_> = self
            .business
            .reminder_candidates(now)
            .iter()
            .map(|t| (t.id.clone(), t.title.clone()))
            .collect();
        for (id, title) in candidates {
            let tag: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
            notifications::send_async(
                "LiveCard · 待办提醒".into(),
                title,
                if tag.is_empty() { "todo".into() } else { tag },
                "todo",
                "LiveCard · 待办提醒",
            );
            self.business.mutate_background(|d| {
                if let Some(t) = d.tasks.iter_mut().find(|t| t.id == id) {
                    t.reminded = Some(now);
                    t.updated = now;
                    t.version += 1;
                }
            });
        }
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() || self.fatal_exit {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("LiveCard · 天气")
            .with_window_icon(window_brand::icon())
            .with_inner_size(PhysicalSize::new(WIDGET_WIDTH, WIDGET_HEIGHT))
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_visible(false)
            .with_window_level(WindowLevel::Normal);
        #[cfg(windows)]
        let attrs = attrs
            .with_active(self.inspect_window)
            .with_skip_taskbar(!self.inspect_window)
            .with_no_redirection_bitmap(self.inspect_window)
            .with_undecorated_shadow(false)
            .with_border_color(None)
            .with_system_backdrop(BackdropType::None)
            .with_corner_preference(CornerPreference::DoNotRound);
        #[cfg(windows)]
        let attrs = if self.inspect_window { attrs } else {
            let Some(host) = desktop::DesktopHost::find() else {
                return;
            };
            let attrs = unsafe { attrs.with_parent_window(Some(host.raw_handle())) };
            self.desktop = Some(host);
            attrs
        };
        let window = match el.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fatal_exit = true;
                diagnostics::fatal(&format!("无法创建天气窗口：{error}"));
                el.exit();
                return;
            }
        };
        if let Some(monitor) = el.primary_monitor().or_else(|| el.available_monitors().next()) {
            #[cfg(windows)]
            let (work_origin, work_size) = desktop::primary_work_area()
                .map(|(x, y, w, h)| ((x, y), (w, h)))
                .unwrap_or(((monitor.position().x, monitor.position().y), (monitor.size().width, monitor.size().height)));
            #[cfg(not(windows))]
            let (work_origin, work_size) = ((monitor.position().x, monitor.position().y), (monitor.size().width, monitor.size().height));
            let (dx, dy) = cards::default_card_position(
                cards::CARD_WEATHER,
                (WIDGET_WIDTH, WIDGET_HEIGHT),
                work_origin,
                work_size,
            );
            let position = PhysicalPosition::new(dx, dy);
            #[cfg(windows)]
            if let Some(host) = &self.desktop {
                let position = desktop::saved_position()
                    .filter(|p| host.contains(*p, WIDGET_WIDTH, WIDGET_HEIGHT))
                    .unwrap_or(position);
                host.set_position(&window, position);
            } else { window.set_outer_position(position); }
            #[cfg(not(windows))]
            window.set_outer_position(position);
        }
        self.egui_ctx.set_zoom_factor(
            (WIDGET_WIDTH as f32 / WIDTH as f32) / window.scale_factor() as f32
        );

        // Windows 优先使用原生 DX12 + 低功耗集显，避开部分旧版 Intel Vulkan 驱动 (igvk64.dll) 的崩溃问题并避免唤醒独显。
        let backends = if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::PRIMARY };
        let mut instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let desktop_mode = cfg!(windows) && !self.inspect_window;
        let mut surface = if desktop_mode { None } else { Some(instance.create_surface(window.clone()).expect("surface")) };
        let adapter = match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
            ..Default::default()
        })) {
            Ok(adapter) => adapter,
            Err(_) => {
                instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
                surface = if desktop_mode { None } else { Some(instance.create_surface(window.clone()).expect("surface")) };
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: surface.as_ref(),
                    force_fallback_adapter: false,
                    ..Default::default()
                }))
                .unwrap_or_else(|error| {
                    diagnostics::fatal(&format!("无法初始化显卡，请检查驱动：{error}"));
                    std::process::exit(1);
                })
            }
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::default(),
            trace: wgpu::Trace::default(),
            memory_hints: Default::default(),
        }))
        .unwrap_or_else(|error| {
            diagnostics::fatal(&format!("无法创建图形设备：{error}"));
            std::process::exit(1);
        });

        let size = window.inner_size();
        let mut config = if let Some(surface) = &surface {
            surface.get_default_config(&adapter, size.width, size.height).expect("surface config")
        } else {
            // 桌面模式直接渲染为 Bgra8Unorm，与 Windows DIBSection 格式一致，免去每帧 CPU 通道交换。
            wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                format: wgpu::TextureFormat::Bgra8Unorm, color_space: wgpu::SurfaceColorSpace::Auto,
                width: size.width, height: size.height, present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2, alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
                view_formats: vec![],
            }
        };
        if config.format == wgpu::TextureFormat::Bgra8UnormSrgb {
            config.format = wgpu::TextureFormat::Bgra8Unorm;
        }
        if self.verify_rounding || self.verify_thunder || self.verify_real {
            if let Some(surface) = &surface {
                assert!(surface.get_capabilities(&adapter).usages.contains(wgpu::TextureUsages::COPY_SRC));
            }
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        if let Some(surface) = &surface { surface.configure(&device, &config); }

        self.desktop_output = desktop_mode.then(|| desktop_output_texture(&device, size, config.format));
        #[cfg(windows)]
        if desktop_mode { self.desktop_bitmap = Some(desktop::LayeredBitmap::new(size.width, size.height).expect("桌面透明位图")); }

        let mut gpu = Gpu::new(device, queue, config.format, size);
        gpu.ensure_scene_textures(self.weather.scene());
        let state = EguiWinitState::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let scene = Scene::new(self.weather.scene(), &gpu.textures);

        // 托盘（所有卡片项由 cards::ALL_CARDS 注册表自动生成）
        let menu = tray_icon::menu::Menu::new();
        let show_item = MenuItem::new("显示", true, None);
        let hide_item = MenuItem::new("隐藏", true, None);
        let quit_item = MenuItem::new("退出", true, None);
        let location_item = MenuItem::new("天气与位置设置…", true, None);
        let center_item = MenuItem::new("打开管理中心…", true, None);
        let card_items: Vec<(&'static str, CheckMenuItem)> = cards::ALL_CARDS
            .iter()
            .map(|c| {
                let title = format!("显示{}卡片", c.label);
                let checked = self.business.data.preferences.card_visible(c.id);
                (c.id, CheckMenuItem::new(title, true, checked, None))
            })
            .collect();
        let refresh_item = MenuItem::new("立即刷新", true, None);
        let real_item = CheckMenuItem::new("使用真实天气", true, !self.simulating, None);
        let autostart_item = CheckMenuItem::new("开机启动", cfg!(windows), self.autostart_enabled, None);
        let simulation = Submenu::new("模拟天气", true);
        let mut weather_items = Vec::new();
        for weather in DEMO {
            let item = CheckMenuItem::new(weather.label(), true, weather == self.weather, None);
            simulation.append(&item).expect("添加模拟天气菜单");
            weather_items.push(item);
        }
        let cycle_item = CheckMenuItem::new("自动轮播（每 6 秒）", true, self.demo, None);
        let _ = menu.append(&show_item);
        let _ = menu.append(&hide_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&center_item);
        for (_, item) in &card_items { let _ = menu.append(item); }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&location_item);
        let _ = menu.append(&refresh_item);
        let _ = menu.append(&real_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        menu.append(&simulation).expect("添加模拟天气子菜单");
        menu.append(&cycle_item).expect("添加自动轮播菜单");
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&autostart_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);
        let tray_icon = brand_tray_icon();
        let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip(format!("模拟天气 · {}", self.weather.label()));
        if let Some(ic) = tray_icon {
            builder = builder.with_icon(ic);
        }
        let tray = match builder.build() {
            Ok(tray) => Some(tray),
            Err(error) => {
                self.fatal_exit = true;
                diagnostics::fatal(&format!("无法创建系统托盘：{error}"));
                el.exit();
                return;
            }
        };
        if let Some(tray) = &tray {
            tray.set_show_menu_on_left_click(false);
        }
        eprintln!("[livecard] window={}x{}, position={:?}, dpi={}, tray={}",
            size.width, size.height, window.outer_position(), window.scale_factor(), tray.is_some());
        #[cfg(windows)]
        if self.verify_rounding {
            #[link(name = "user32")]
            unsafe extern "system" { fn GetWindowLongW(hwnd: isize, index: i32) -> i32; }
            #[link(name = "dwmapi")]
            unsafe extern "system" {
                fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const u32, size: u32) -> i32;
            }
            if let winit::raw_window_handle::RawWindowHandle::Win32(h) = window.window_handle().expect("handle").as_raw() {
                let raw = h.hwnd.get();
                let border = 0xfffffffe;
                let corner = 1;
                unsafe {
                    assert_eq!(GetWindowLongW(raw, -20) & 0x00000008, 0, "天气小组件仍带有 WS_EX_TOPMOST 置顶属性");
                    if self.desktop.is_none() {
                        assert_ne!(GetWindowLongW(raw, -20) & 0x00200000, 0, "WS_EX_NOREDIRECTIONBITMAP 未启用");
                    }
                    // DWM 顶层窗口属性不适用于桌面子窗口；子窗口本身没有系统边框。
                    if self.desktop.is_none() {
                        assert_eq!(DwmSetWindowAttribute(raw, 34, &border, 4), 0, "禁用系统边框失败");
                        assert_eq!(DwmSetWindowAttribute(raw, 33, &corner, 4), 0, "禁用系统圆角失败");
                    } else { assert_eq!(GetWindowLongW(raw, -16) & 0x00c00000, 0); }
                }
                println!("窗口属性验证通过：不置顶、无重定向白底、无系统边框、无系统圆角");
            }
        }

        if self.verify_tray {
            let handler = self.menu_handler.clone();
            let proxy = self.proxy.clone();
            let show_id = show_item.id().clone();
            let hide_id = hide_item.id().clone();
            // 使用托盘真正注册的回调，验证窗口隐藏、主循环休眠后仍能恢复。
            std::thread::spawn(move || {
                for visible in [false, true, true, false, true, false, true] {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    handler(MenuEvent { id: if visible { show_id.clone() } else { hide_id.clone() } });
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let _ = proxy.send_event(AppEvent::VerifyVisibility(visible));
                }
                let _ = proxy.send_event(AppEvent::VerificationDone);
            });
        }
        if self.verify_scenes {
            let handler = self.menu_handler.clone();
            let proxy = self.proxy.clone();
            let weather_ids: Vec<_> = weather_items.iter().map(|item| item.id().clone()).collect();
            let cycle_id = cycle_item.id().clone();
            let hide_id = hide_item.id().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(250));
                handler(MenuEvent { id: hide_id });
                for (index, weather) in DEMO.iter().copied().enumerate() {
                    handler(MenuEvent { id: weather_ids[index].clone() });
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    let _ = proxy.send_event(AppEvent::VerifyScene { weather, demo: false });
                }
                handler(MenuEvent { id: cycle_id });
                std::thread::sleep(std::time::Duration::from_secs_f32(DEMO_SECS + 1.0));
                let _ = proxy.send_event(AppEvent::VerifyScene { weather: DEMO[0], demo: true });
                handler(MenuEvent { id: weather_ids[1].clone() });
                // 超过轮播周期后仍停留在手动选中的雨天。
                std::thread::sleep(std::time::Duration::from_secs_f32(DEMO_SECS + 1.0));
                let _ = proxy.send_event(AppEvent::VerifyScene { weather: DEMO[1], demo: false });
                let _ = proxy.send_event(AppEvent::ScenesVerificationDone);
            });
        }

        self.window = Some(window);
        self.surface = surface;
        self.config = Some(config);
        self.gpu = Some(gpu);
        self.instance = Some(instance);
        self.adapter = Some(adapter);
        self.egui_state = Some(state);
        self.scene = Some(scene);
        self.tray = tray;
        self.center_item=Some(center_item);
        self.card_items=card_items;
        self.show_item = Some(show_item);
        self.hide_item = Some(hide_item);
        self.quit_item = Some(quit_item);
        self.weather_items = weather_items;
        self.cycle_item = Some(cycle_item);
        self.location_item = Some(location_item);
        self.refresh_item = Some(refresh_item);
        self.real_item = Some(real_item);
        self.autostart_item = Some(autostart_item);
        self.last_frame = std::time::Instant::now();
        self.refresh_tray();
        let window = self.window.as_ref().expect("window");
        window.set_visible(self.visible);
        #[cfg(windows)]
        if let Some(host) = &self.desktop { host.show_above_icons(window); }
        if !self.simulating && self.settings.location.is_some() && !self.fetching { self.request_weather(true); }
        self.window.as_ref().expect("window").request_redraw();
        if self.verify_precipitation || self.open_precipitation_on_start {
            let _ = self.proxy.send_event(AppEvent::OpenPrecipitation);
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::OpenPrecipitation => self.open_precipitation(el),
            AppEvent::RetryWeather => self.request_weather(false),
            AppEvent::Show => {
                eprintln!("[instance] 收到唤醒请求，恢复已有卡片");
                self.set_visible(true);
                self.manager.go(business_ui::Page::Tasks);
                if !self.location_dialog.open {
                    self.location_dialog.show_settings(&self.settings);
                }
                if let Some(window) = &self.manager_window {
                    window.window.set_minimized(false);
                    window.window.set_visible(true);
                    window.window.focus_window();
                    window.window.request_redraw();
                }
                if let Some(settings) = &self.settings_window { settings.window.set_minimized(false); settings.window.focus_window(); }
            }
            AppEvent::Menu(event) => {
                if self.center_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    self.manager.go(business_ui::Page::Tasks);
                    if let Some(w) = &self.manager_window {
                        w.window.set_minimized(false);
                        w.window.set_visible(true);
                        w.window.focus_window();
                        w.window.request_redraw();
                    }
                } else if let Some((card_id, _)) = self.card_items.iter().find(|(_, i)| event.id == *i.id()).map(|(id, i)| (*id, i)) {
                    let next = !self.business.data.preferences.card_visible(card_id);
                    self.business.mutate(|d| d.preferences.set_card_visible(card_id, next));
                    if card_id == cards::CARD_WEATHER {
                        self.set_visible(next);
                    }
                } else if self.quit_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    el.exit();
                } else if self.show_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    self.set_visible(true);
                } else if self.hide_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    self.set_visible(false);
                } else if self.location_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    self.open_location_settings();
                } else if self.refresh_item.as_ref().is_some_and(|i| event.id == *i.id())
                    || self.real_item.as_ref().is_some_and(|i| event.id == *i.id())
                {
                    self.use_real_weather();
                } else if self.autostart_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    self.toggle_autostart();
                } else if let Some(index) = self.weather_items.iter().position(|i| event.id == *i.id()) {
                    self.select_weather(index);
                } else if self.cycle_item.as_ref().is_some_and(|i| event.id == *i.id()) {
                    self.demo = !self.demo;
                    if self.demo { self.simulating = true; self.data = card_data(self.weather); }
                    self.demo_index = DEMO.iter().position(|w| *w == self.weather).unwrap_or(0);
                    self.demo_t = 0.0;
                    self.refresh_tray();
                    if self.demo { self.set_visible(true); }
                }
            }
            AppEvent::Tray(TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up, ..
            } | TrayIconEvent::DoubleClick { button: tray_icon::MouseButton::Left, .. }) => self.set_visible(true),
            AppEvent::Tray(TrayIconEvent::Click { button: tray_icon::MouseButton::Right, .. }) => self.sync_autostart(),
            AppEvent::Tray(_) => {}
            AppEvent::VerifyVisibility(expected) => {
                assert_eq!(self.visible, expected, "托盘回调未切换应用状态");
                assert_eq!(self.window.as_ref().expect("window").is_visible(), Some(expected), "窗口显示状态不匹配");
                assert!(self.frames > 0, "窗口未呈现帧");
                if expected {
                    assert!(self.frames > self.verified_frames, "托盘恢复后没有呈现新帧");
                }
                self.verified_frames = self.frames;
                self.verified_steps += 1;
                eprintln!("[verify] step={} visible={} frames={}", self.verified_steps, expected, self.frames);
            }
            AppEvent::VerificationDone => {
                assert_eq!(self.verified_steps, 7);
                println!("托盘验证通过：隐藏、休眠后显示、重复显示，共 7 步");
                el.exit();
            }
            AppEvent::VerifyScene { weather, demo } => {
                assert_eq!(self.weather, weather, "模拟菜单未切换天气");
                assert_eq!(self.scene.as_ref().expect("scene").kind, weather.scene());
                assert_eq!(self.demo, demo, "轮播状态错误");
                assert_eq!(self.cycle_item.as_ref().expect("cycle item").is_checked(), demo);
                assert_eq!(self.weather_items.iter().filter(|i| i.is_checked()).count(), 1, "模拟菜单应仅选中一个天气");
                let index = DEMO.iter().position(|w| *w == weather).expect("weather index");
                assert!(self.weather_items[index].is_checked());
                assert_eq!(self.window.as_ref().expect("window").is_visible(), Some(true));
                assert!(self.frames > self.scene_verified_frames, "模拟天气没有呈现新帧");
                assert_eq!(self.fade, 1.0, "场景淡入未完成");
                self.scene_verified_frames = self.frames;
                self.verified_scenes += 1;
                eprintln!("[verify scenes] {} {:?}, cycle={}, frames={}", self.verified_scenes, weather, demo, self.frames);
            }
            AppEvent::ScenesVerificationDone => {
                assert_eq!(self.verified_scenes, 10);
                println!("模拟天气验证通过：8 个场景、自动轮播、手动切换停止轮播");
                el.exit();
            }
            AppEvent::SettingsAction(action) => { if self.location_dialog.open { self.handle_settings_action(action); } },
            AppEvent::WeatherResult { request_id, result } => {
                if request_id != self.weather_request_id { return; }
                self.fetching = false;
                match result {
                    Ok(snapshot) => {
                        let snapshot = *snapshot;
                        if self.settings.provider == qweather::WeatherProvider::QWeather {
                            self.last_qweather_request = Some(std::time::Instant::now());
                        }
                        if self.settings.network_location {
                            self.settings.location = Some(snapshot.location.clone());
                            if let Err(error) = weather_data::save_settings(&self.settings) { eprintln!("{error}"); }
                        }
                        self.cached = false;
                        self.last_weather_error.clear();
                        if !ui_feedback::is_verify_mode() {
                            let settings_copy = self.settings.clone();
                            let snap_copy = snapshot.clone();
                            std::thread::spawn(move || {
                                if let Err(error) = weather_cache::save(&settings_copy, &snap_copy) {
                                    eprintln!("[cache] 保存天气失败：{error}");
                                }
                            });
                        }
                        if !self.simulating {
                            self.switch(snapshot.weather);
                            self.data = snapshot.data.clone();
                            eprintln!("[weather] {} {} {}，五列逐小时、五天预报已更新", self.data.city, self.data.summary, temperature(self.data.temp));
                        }
                        self.last_real = Some(snapshot);
                        self.check_notifications();
                        self.next_notification_check = std::time::Instant::now() + std::time::Duration::from_secs(60);
                    }
                    Err(error) => {
                        if self.verify_real { panic!("真实天气验证失败：{error}"); }
                        eprintln!("[weather] {error}");
                        if self.settings.provider == qweather::WeatherProvider::QWeather && error.contains("429") {
                            self.last_qweather_request = Some(std::time::Instant::now());
                        }
                        self.last_weather_error = format!("最近更新失败：{error}");
                        if !self.simulating {
                            self.data.status = if self.cached { "更新失败 · 显示缓存天气".into() } else if self.last_real.is_some() { "更新失败 · 显示上次天气".into() } else { "获取失败 · 点击重试".into() };
                        }
                        let retry_seconds = if self.settings.provider == qweather::WeatherProvider::QWeather { self.settings.refresh_seconds() } else { 60 };
                        self.next_refresh = std::time::Instant::now() + std::time::Duration::from_secs(retry_seconds);
                    }
                }
                self.refresh_tray();
                if let Some(window) = &self.window { window.request_redraw(); }
            }
            AppEvent::LocationResult { request_id, result } => {
                if request_id != self.location_request_id || !self.location_dialog.open { return; }
                self.location_dialog.locating = false;
                match result {
                    Ok(location) => self.location_dialog.set_location(location),
                    Err(error) => self.location_dialog.message = error,
                }
                if let Some(settings) = &self.settings_window { settings.window.request_redraw(); }
                if let Some(manager) = &self.manager_window { manager.window.request_redraw(); }
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.fatal_exit {
            return;
        }
        if self.window.is_none() {
            self.resumed(el);
            if self.window.is_none() {
                el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_secs(1)));
                return;
            }
        }
        let now = std::time::Instant::now();
        #[cfg(windows)]
        let mut shared_host = None;
        #[cfg(windows)]
        {
            let any_desktop_visible = self.visible || self.card_windows.values().any(|w| w.visible);
            if now >= self.next_desktop_check {
                if theme_palette::selected() == theme_palette::Theme::System {
                    theme_palette::refresh_system();
                }
                if any_desktop_visible && !self.inspect_window {
                    shared_host = desktop::DesktopHost::find();
                    if let (Some(current), Some(host), Some(window)) = (shared_host, &mut self.desktop, &self.window)
                        && let Err(error) = host.sync_with(current, window)
                    {
                        eprintln!("[desktop] {error}");
                    }
                }
                self.next_desktop_check = now + std::time::Duration::from_secs(2);
            }
            if self.pending_position.is_some_and(|(_, deadline)| now >= deadline) {
                let (position, _) = self.pending_position.take().expect("待保存位置");
                if let Err(error) = desktop::save_position(position) { eprintln!("[desktop] 保存位置失败：{error}"); }
            }
        }
        self.sync_settings_window(el);
        self.check_timer_notifications();
        #[cfg(windows)]
        self.sync_business_windows(el, shared_host);
        #[cfg(not(windows))]
        self.sync_business_windows(el, None);
        if self.manager.toggle_autostart { self.manager.toggle_autostart = false; self.toggle_autostart(); }
        if now >= self.next_notification_check {
            self.check_notifications();
            self.check_task_notifications();
            self.next_notification_check = now + std::time::Duration::from_secs(60);
        }
        if !self.simulating && !self.fetching && self.settings.location.is_some() && now >= self.next_refresh {
            self.request_weather(false);
        }

        // 辅助窗口（管理中心/设置/降水详情）按需重绘：仅在有动画、校验或 egui 请求定时刷新时唤醒，静止时 0 FPS。
        if let Some(settings) = &self.settings_window
            && settings.needs_repaint()
        {
            settings.window.request_redraw();
        }
        if let Some(details) = &self.precipitation_window
            && details.needs_repaint()
        {
            details.window.request_redraw();
        }
        if let Some(manager) = &self.manager_window
            && (manager.needs_repaint()
                || (self.manager.animating() && manager.last_frame.elapsed() >= std::time::Duration::from_millis(16)))
        {
            manager.window.request_redraw();
        }

        // 天气卡片在晴天静止或开启减少动态效果且非淡入过渡时，自动降频到 1Hz，大幅降低空闲 GPU/CPU 消耗。
        let weather_static = !self.demo
            && self.fade >= 1.0
            && !self.verify_rounding
            && !self.verify_scenes
            && !self.verify_thunder
            && !self.verify_desktop
            && !self.verify_tray
            && !self.verify_real
            && (self.weather == Weather::Sunny || !ui_feedback::motion_allowed());
        let weather_interval = if weather_static {
            std::time::Duration::from_secs(1)
        } else {
            FRAME_INTERVAL
        };
        let mut wake = self.next_notification_check;
        if let Some(deadline) = self.business.data.timer.deadline {
            let seconds = deadline.saturating_sub(business::now()).max(1) as u64;
            wake = wake.min(now + std::time::Duration::from_secs(seconds.min(1)));
        }
        if !self.simulating && self.settings.location.is_some() && !self.fetching {
            wake = wake.min(self.next_refresh);
        }
        #[cfg(windows)]
        if self.visible || self.card_windows.values().any(|w| w.visible) {
            wake = wake.min(self.next_desktop_check);
        }
        if self.visible {
            let widget_deadline = self.last_frame + weather_interval;
            if now >= widget_deadline {
                if let Some(w) = &self.window { w.request_redraw(); }
                wake = wake.min(now + weather_interval);
            } else {
                wake = wake.min(widget_deadline);
            }
        }
        if let Some(s) = &self.settings_window
            && let Some(t) = s.next_wakeup()
        {
            wake = wake.min(t);
        }
        if let Some(p) = &self.precipitation_window
            && let Some(t) = p.next_wakeup()
        {
            wake = wake.min(t);
        }
        if let Some(m) = &self.manager_window {
            if self.manager.animating() {
                wake = wake.min(now + std::time::Duration::from_millis(16));
            } else if let Some(t) = m.next_wakeup() {
                wake = wake.min(t);
            }
        }
        #[cfg(windows)]
        for w in self.card_windows.values() {
            if w.visible {
                if w.animating(&self.manager) {
                    wake = wake.min(now + std::time::Duration::from_millis(16));
                } else {
                    let ms = if ui_feedback::is_verify_mode() { 500 } else { w.refresh_ms(&self.business) };
                    wake = wake.min(w.last_frame + std::time::Duration::from_millis(ms));
                }
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(wake));
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: winit::window::WindowId, event: WindowEvent) {
        if self.manager_window.as_ref().is_some_and(|w| w.window.id() == id) {
            if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
                self.manager.open = false;
                self.manager_window = None;
                self.location_dialog.open = false;
                return;
            }
            if let (Some(w), Some(gpu)) = (&mut self.manager_window, &self.gpu) {
                w.on_event(&event, &gpu.device);
                if matches!(event, WindowEvent::RedrawRequested) {
                    if let Some(action) = w.draw_manager(&mut self.manager, &mut self.business, &mut self.location_dialog, self.autostart_enabled, &gpu.device, &gpu.queue) {
                        let _ = self.proxy.send_event(AppEvent::SettingsAction(action));
                    }
                    if w.verified { el.exit(); }
                }
            }
            return;
        }
        #[cfg(windows)]
        if let Some(card_id) = self
            .card_windows
            .iter()
            .find(|(_, w)| w.window.id() == id)
            .map(|(cid, _)| *cid)
        {
            if matches!(event, WindowEvent::Destroyed) {
                self.card_windows.remove(card_id);
                return;
            }
            if matches!(event, WindowEvent::CloseRequested) {
                self.business.mutate(|d| d.preferences.set_card_visible(card_id, false));
                return;
            }
            if let (Some(w), Some(gpu)) = (self.card_windows.get_mut(card_id), &self.gpu) {
                w.event(&event, &self.business);
                if matches!(event, WindowEvent::RedrawRequested) {
                    w.draw(gpu, &mut self.manager, &mut self.business, self.verify_cards);
                }
            }
            return;
        }
        if self.precipitation_window.as_ref().is_some_and(|window| window.window.id() == id) {
            let close = matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) || matches!(&event,
                WindowEvent::KeyboardInput { event, .. } if event.state == winit::event::ElementState::Pressed && event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape));
            if close { self.precipitation_window = None; eprintln!("[precipitation] 详情已关闭，天气卡片继续运行"); return; }
            if let (Some(window), Some(gpu)) = (&mut self.precipitation_window, &self.gpu) {
                window.on_event(&event, &gpu.device);
            }
            if matches!(event, WindowEvent::RedrawRequested) {
                let details = self.precipitation_details();
                if let (Some(window), Some(gpu)) = (&mut self.precipitation_window, &self.gpu) {
                    window.draw_detail(&details, &gpu.device, &gpu.queue);
                    if window.verified { el.exit(); }
                }
            }
            if self.precipitation_window.as_ref().is_some_and(|window| window.close_requested) { self.precipitation_window = None; eprintln!("[precipitation] 详情已关闭，天气卡片继续运行"); }
            return;
        }
        if self.settings_window.as_ref().is_some_and(|settings| settings.window.id() == id) {
            let close = matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) || matches!(&event,
                WindowEvent::KeyboardInput { event, .. } if event.state == winit::event::ElementState::Pressed && event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape));
            if close { self.close_location_settings(); return; }
            if let (Some(settings), Some(gpu)) = (&mut self.settings_window, &self.gpu) {
                settings.on_event(&event, &gpu.device);
                if matches!(event, WindowEvent::RedrawRequested) {
                    if let Some(action) = settings.draw(&mut self.location_dialog, &gpu.device, &gpu.queue) {
                        let _ = self.proxy.send_event(AppEvent::SettingsAction(action));
                    }
                    if settings.verified { el.exit(); }
                }
            }
            self.sync_settings_window(el);
            return;
        }
        if self.window.as_ref().is_none_or(|window| window.id() != id) { return; }
        if let (Some(w), Some(state)) = (&self.window, &mut self.egui_state) {
            let _ = state.on_window_event(w, &event);
        }
        match event {
            #[cfg(windows)]
            WindowEvent::Destroyed if self.desktop.is_some() => {
                // Explorer 重建桌面后释放旧窗口、托盘与 GPU 资源，下轮 resumed() 自动重建。
                self.tray = None;
                self.settings_window = None;
                self.manager_window = None;
                self.card_windows.clear();
                self.precipitation_window = None;
                self.surface = None;
                self.window = None;
                self.config = None;
                self.egui_state = None;
                self.desktop_output = None;
                self.gpu = None;
                self.adapter = None;
                self.instance = None;
                self.desktop = None;
                self.desktop_bitmap = None;
                self.frames = 0;
            }
            #[cfg(windows)]
            WindowEvent::Moved(position) if self.desktop.is_some() => {
                let position = self.window.as_ref().and_then(|w| w.outer_position().ok()).unwrap_or(position);
                self.pending_position = Some((position, std::time::Instant::now() + std::time::Duration::from_millis(600)));
            }
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.egui_ctx.set_zoom_factor((WIDGET_WIDTH as f32 / WIDTH as f32) / scale_factor as f32);
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == winit::event::ElementState::Pressed {
                    if event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) {
                        if self.settings_window.is_some() { self.close_location_settings(); }
                        else if self.inspect_window || !cfg!(windows) { el.exit(); }
                    }
                    if event.logical_key == winit::keyboard::Key::Character("l".into())
                        && !self.location_dialog.open
                    {
                        self.open_location_settings();
                    }
                }
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                let locked = self.business.data.preferences.card_locked(cards::CARD_WEATHER);
                let hit_interactive = self
                    .egui_ctx
                    .pointer_latest_pos()
                    .is_some_and(|position| card_ui::interactive_rect(&self.data, position));
                if !locked && !hit_interactive && let Some(w) = &self.window {
                    let _ = w.drag_window();
                }
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    let surface = self.surface.as_ref();
                    let device = self.gpu.as_ref().map(|g| &g.device);
                    let config = self.config.as_mut();
                    if let (Some(surface), Some(device), Some(config)) = (surface, device, config) {
                        config.width = size.width;
                        config.height = size.height;
                        surface.configure(device, config);
                    }
                    if self.desktop_output.is_some()
                        && let (Some(gpu), Some(config)) = (&self.gpu, &mut self.config)
                    {
                        config.width = size.width;
                        config.height = size.height;
                        self.desktop_output = Some(desktop_output_texture(&gpu.device, size, config.format));
                    }
                }
            }
            WindowEvent::RedrawRequested => self.draw(el),
            _ => {}
        }
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        #[cfg(windows)]
        for w in self.card_windows.values_mut() {
            w.flush(&mut self.business);
        }
        #[cfg(windows)]
        if let Some((position, _)) = self.pending_position.take()
            && let Err(error) = desktop::save_position(position)
        {
            eprintln!("[desktop] 保存位置失败：{error}");
        }
    }
}

impl App {
    fn draw(&mut self, _el: &ActiveEventLoop) {
        if !self.visible { return; }
        let now = std::time::Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;

        if self.demo {
            self.demo_t += dt;
            if self.demo_t >= DEMO_SECS {
                self.demo_t = 0.0;
                self.demo_index = (self.demo_index + 1) % DEMO.len();
                self.switch(DEMO[self.demo_index]);
            }
        }
        if !self.simulating
            && let Some(snapshot) = &self.last_real
        {
            self.data.notice = snapshot.notice();
        }

        if self.fade < 1.0 {
            self.fade = (self.fade + dt * 1000.0 / SCENE_FADE_MS).min(1.0);
            if self.fade >= 1.0 {
                self.prev_scene = None;
            }
        }

        let (Some(window), Some(gpu), Some(scene)) =
            (&self.window, &mut self.gpu, &mut self.scene)
        else { return };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }

        scene.update(dt);
        if let Some(prev) = &mut self.prev_scene { prev.update(dt); }

        let b_view = gpu.off_b.clone();
        gpu.render_scene(scene, &b_view, self.weather, &self.data);

        let use_prev = self.prev_scene.is_some() && self.fade < 1.0;
        if use_prev
            && let Some(prev) = &self.prev_scene
        {
            let a_view = gpu.off_a.clone();
            gpu.render_scene(prev, &a_view, self.prev_weather, &self.prev_data);
        }

        let frame = if let Some(surface) = &self.surface {
            Some(match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(f) => f,
                wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                other => {
                    eprintln!("[livecard] surface state: {:?}, reconfiguring", other);
                    if let Some(config) = &mut self.config {
                        config.width = size.width;
                        config.height = size.height;
                        surface.configure(&gpu.device, config);
                    }
                    window.request_redraw();
                    return;
                }
            })
        } else {
            None
        };
        let Some(texture) = frame.as_ref().map(|frame| &frame.texture).or(self.desktop_output.as_ref()) else {
            return;
        };
        let tex_size = texture.size();
        if tex_size.width == 0 || tex_size.height == 0 {
            return;
        }
        let target = texture.create_view(&Default::default());
        let render_size = PhysicalSize::new(tex_size.width, tex_size.height);
        let format = self.config.as_ref().expect("config").format;
        gpu.resize_composed(render_size, format);
        gpu.composite(&gpu.composed, self.fade, false);

        if !self.no_egui {
            let Some(mut state) = self.egui_state.take() else { return };
            self.egui_ctx.set_zoom_factor(
                (render_size.width as f32 / WIDTH as f32) / window.scale_factor() as f32
            );
            let mut input = state.take_egui_input(window);
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO, egui::vec2(WIDTH as f32, HEIGHT as f32)
            ));
            let mut card_action = card_ui::CardAction::default();
            let full_output = self.egui_ctx.run_ui(input, |ctx| {
                card_action = ui(ctx, self.weather, &self.data);
            });
            if card_action.open_details { let _ = self.proxy.send_event(AppEvent::OpenPrecipitation); }
            if card_action.retry { let _ = self.proxy.send_event(AppEvent::RetryWeather); }
            state.handle_platform_output(window, full_output.platform_output);
            let pixels_per_point = full_output.pixels_per_point;
            let jobs = self.egui_ctx.tessellate(full_output.shapes, pixels_per_point);
            let screen = ScreenDescriptor {
                size_in_pixels: [render_size.width, render_size.height],
                pixels_per_point,
            };
            let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("egui") });
            let callbacks = gpu.egui.update_buffers(&gpu.device, &gpu.queue, &mut encoder, &jobs, &screen);
            for (id, deltas) in &full_output.textures_delta.set {
                for delta in deltas {
                    gpu.egui.update_texture(&gpu.device, &gpu.queue, *id, delta);
                }
            }
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &gpu.composed,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                gpu.egui.render(&mut pass.forget_lifetime(), &jobs, &screen);
            }
            gpu.queue.submit(callbacks.into_iter().chain(std::iter::once(encoder.finish())));
            for id in &full_output.textures_delta.free {
                gpu.egui.free_texture(id);
            }
            self.egui_state = Some(state);
        }
        gpu.composite(&target, 1.0, true);
        if self.verify_real && self.last_real.is_some() && self.fade == 1.0 && self.frames > 8 {
            assert!(!self.simulating);
            assert!(self.data.temp.is_finite());
            assert!(self.data.hourly.iter().all(|row| row.1.is_finite()));
            assert!(self.data.days.iter().all(|row| row.3.is_finite() && row.4.is_finite()));
            gpu.verify_rounding(texture);
            println!("真实天气渲染验证通过：实况、动态小时和日期、五天预报、降水提醒、透明圆角");
            _el.exit();
        }
        if self.verify_rounding && self.frames >= 8 {
            gpu.verify_rounding(texture);
            self.verify_rounding = false;
            if !self.verify_tray && !self.verify_scenes && !self.verify_thunder && !self.verify_desktop { _el.exit(); }
        }
        if self.verify_thunder {
            let intensity = scene.thunder.as_ref().expect("雷阵雨应有闪电状态").intensity();
            match self.thunder_verification_stage {
                0 if self.frames >= 12 && intensity == 0.0 => {
                    self.thunder_baseline = gpu.read_texture(texture).expect("读取雷雨平静帧");
                    image::save_buffer("verified-thunder-calm.png", &self.thunder_baseline, render_size.width, render_size.height, image::ColorType::Rgba8).expect("保存雷雨平静帧");
                    self.thunder_verification_stage = 1;
                }
                1 | 3 if intensity > 0.7 => {
                    let rgba = gpu.read_texture(texture).expect("读取雷雨闪光帧");
                    let mut difference = 0.0f32;
                    let mut bright_pixels = 0;
                    let mut count = 0;
                    for y in 4..112 {
                        for x in 174..267 {
                            let index = ((y * render_size.width + x) * 4) as usize;
                            let current = rgba[index..index + 3].iter().map(|v| *v as f32).sum::<f32>() / 3.0;
                            let baseline = self.thunder_baseline[index..index + 3].iter().map(|v| *v as f32).sum::<f32>() / 3.0;
                            difference += current - baseline;
                            if current - baseline > 60.0 { bright_pixels += 1; }
                            count += 1;
                        }
                    }
                    let average = difference / count as f32;
                    assert!(average > 12.0, "天空没有实际闪光：平均亮度差={average}");
                    assert!(bright_pixels > 50, "没有实际闪电线条：亮像素={bright_pixels}");
                    let filename = if self.thunder_verification_stage == 1 { "verified-thunder-flash.png" } else { "verified-thunder-flash-2.png" };
                    image::save_buffer(filename, &rgba, render_size.width, render_size.height, image::ColorType::Rgba8).expect("保存闪电帧");
                    eprintln!("[verify thunder] 闪光阶段={} 平均亮度差={average:.1} 闪电亮像素={bright_pixels}", self.thunder_verification_stage);
                    self.thunder_verification_stage += 1;
                }
                2 if intensity == 0.0 => { self.thunder_verification_stage = 3; }
                4 if intensity == 0.0 => {
                    gpu.verify_rounding(texture);
                    println!("雷雨 GPU 验证通过：两次实际闪光、分叉闪电、闪光间隔、圆角透明");
                    _el.exit();
                }
                _ => {}
            }
            assert!(self.frames < 300, "等待闪电验证超时");
        }
        #[cfg(windows)]
        if let Some(bitmap) = &mut self.desktop_bitmap {
            let is_bgra = matches!(texture.format(), wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
            match gpu.read_texture_raw(texture) {
                Ok(raw) => {
                    let result = if is_bgra {
                        bitmap.present_bgra(window, &raw, render_size.width, render_size.height)
                    } else {
                        bitmap.present(window, &raw, render_size.width, render_size.height)
                    };
                    if let Err(err) = result {
                        eprintln!("[desktop] 呈现天气透明帧跳过：{err}");
                    }
                }
                Err(err) => {
                    eprintln!("[desktop] GPU 回读天气帧跳过：{err}");
                }
            }
        }
        self.frames += 1;
        if self.verify_desktop && self.frames >= 12 {
            #[cfg(windows)]
            {
                let host = self.desktop.as_ref().expect("桌面宿主");
                let window = self.window.as_ref().expect("天气卡片");
                host.verify(window);
                if let Some((original, moved, since)) = self.desktop_verification {
                    if since.elapsed() < std::time::Duration::from_millis(1000) { return; }
                    assert_eq!(window.outer_position().unwrap(), moved, "桌面子窗口移动失败");
                    assert_eq!(desktop::saved_position(), Some(moved), "移动后的位置没有保存");
                    if self.verify_desktop_screen {
                        desktop::verify_screen(window, &gpu.read_texture(texture).expect("屏幕核对像素"), render_size.width, render_size.height);
                    }
                    host.set_position(window, original);
                    desktop::save_position(original).expect("恢复验证前的位置");
                    self.pending_position = None;
                } else {
                    let original = window.outer_position().unwrap();
                    let moved = [
                        PhysicalPosition::new(original.x - 64, original.y),
                        PhysicalPosition::new(original.x + 64, original.y),
                        PhysicalPosition::new(original.x, original.y + 32),
                        PhysicalPosition::new(original.x, original.y - 32),
                    ].into_iter().find(|p| host.contains(*p, WIDGET_WIDTH, WIDGET_HEIGHT)).expect("可移动的桌面区域");
                    host.set_position(window, moved);
                    self.desktop_verification = Some((original, moved, std::time::Instant::now()));
                    return;
                }
            }
            assert_eq!(self.window.as_ref().expect("天气卡片").inner_size(), PhysicalSize::new(WIDGET_WIDTH, WIDGET_HEIGHT));
            println!("桌面嵌入验证通过：实际桌面子窗口、无置顶和任务栏窗口、固定大小、移动及位置保存、持续呈现 {} 帧", self.frames);
            _el.exit();
        }
        if let Some(frame) = frame { gpu.queue.present(frame); }
    }
}

fn desktop_output_texture(device: &wgpu::Device, size: PhysicalSize<u32>, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("desktop-widget-output"),
        size: wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let verifying = args.iter().any(|arg| arg.starts_with("--verify-"));
    if args.iter().any(|a| a == "--verify-audio" || a == "--verify-audio-playback") {
        if let Err(error) = ui_feedback::verify(args.iter().any(|a| a == "--verify-audio-playback")) { eprintln!("{error}"); std::process::exit(1); }
        return;
    }
    #[cfg(windows)]
    if args.iter().any(|arg| arg == "--verify-instance") {
        if let Err(error) = single_instance::verify() { eprintln!("{error}"); std::process::exit(1); }
        return;
    }
    if args.iter().any(|arg| arg == "--verify-notification") {
        match notifications::send("LiveCard · 通知验证", "雨雪通知已连接到 Windows，点击通知可显示天气卡片。", "verify") {
            Ok(()) => println!("系统通知验证通过：Windows 接受通知，点击通过应用协议恢复卡片"),
            Err(error) => { eprintln!("{error}"); std::process::exit(1); }
        }
        return;
    }
    if args.iter().any(|a| a == "--verify-autostart") {
        if let Err(error) = autostart::verify() { eprintln!("{error}"); std::process::exit(1); }
        return;
    }
    if args.iter().any(|a| a == "--verify-network") {
        match weather_data::locate() {
            Ok(location) => println!("网络定位验证通过：{}（公网 IP 的大致位置）", location.place),
            Err(error) => { eprintln!("{error}"); std::process::exit(1); }
        }
        return;
    }
    if args.iter().any(|a| a == "--verify-live") {
        let (settings, _) = weather_data::load_settings();
        let result = settings.validate_weather().and_then(|_| settings.location.as_ref().ok_or("请先设置位置".into()))
            .and_then(|location| weather_data::fetch(location, &settings));
        match result {
            Ok(snapshot) => println!("真实数据验证通过：{} {} {}，{}，五个小时、五天预报，{}", snapshot.data.city, snapshot.data.summary, temperature(snapshot.data.temp), snapshot.data.status, snapshot.notice()),
            Err(error) => { eprintln!("{error}"); std::process::exit(1); }
        }
        return;
    }
    let demo = args.iter().any(|a| a == "--demo-scenes");
    let verify_thunder = args.iter().any(|a| a == "--verify-thunder");
    let weather = if verify_thunder { Weather::Thunder } else { args
        .iter()
        .position(|a| a == "--weather")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<usize>().ok())
        .and_then(|i| DEMO.get(i).copied())
        .unwrap_or(Weather::Sunny) };

    let no_egui = args.iter().any(|a| a == "--no-egui");
    let inspect_window = args.iter().any(|a| a == "--inspect-window");
    let verify_desktop = args.iter().any(|a| a == "--verify-desktop" || a == "--verify-desktop-screen");
    let verify_tray = args.iter().any(|a| a == "--verify-tray");
    let verify_rounding = args.iter().any(|a| a == "--verify-rounding");
    let verify_scenes = args.iter().any(|a| a == "--verify-scenes");
    let verify_real = args.iter().any(|a| a == "--verify-real");
    let verify_settings = args.iter().any(|a| a == "--verify-settings");
    let verify_cards = args.iter().any(|a| a == "--verify-cards");
    let verify_manager = args.iter().any(|a| a == "--verify-manager");
    let verify_countdowns = args.iter().any(|a| a == "--verify-countdowns");
    let verify_precipitation = args.iter().any(|a| a == "--verify-precipitation");
    let open_precipitation = args.iter().any(|a| a == "--precipitation");
    let open_settings = verify_settings || args.iter().any(|a| a == "--settings");
    let real_mode = verify_real || !(demo || verify_settings || verify_desktop || verify_thunder || verify_scenes || verify_tray || verify_rounding || verify_precipitation || verify_manager || verify_cards || verify_countdowns || args.iter().any(|a| a == "--weather"));

    // 先做单实例检查，再初始化日志文件：避免二次启动唤醒已有实例时因轮换 livecard.log 触发文件占用报错。
    #[cfg(windows)]
    let mut running_instance = if !verifying && !inspect_window && real_mode {
        match single_instance::Instance::acquire("RainReminder.LiveCard") {
            Ok(Some(instance)) => Some(instance),
            Ok(None) => { eprintln!("[instance] 已唤醒运行中的卡片"); return; }
            Err(error) => { diagnostics::fatal(&error); std::process::exit(1); }
        }
    } else { None };

    if !verifying {
        if let Err(error) = diagnostics::initialize() {
            diagnostics::fatal(&format!("无法创建本地日志：{error}"));
            std::process::exit(1);
        }
        let original_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            original_hook(info);
            diagnostics::fatal(&format!("程序遇到错误，将退出：{info}"));
        }));
    }
    // 在任何窗口创建之前声明进程 AUMID，符合 Windows Toast 通知 API 规范。
    notifications::initialize_app_id();

    let weather = if real_mode { Weather::Dull } else { weather };
    let event_loop = winit::event_loop::EventLoop::<AppEvent>::with_user_event().build().expect("event loop");
    let proxy = event_loop.create_proxy();
    #[cfg(windows)]
    if let Some(instance) = &mut running_instance { instance.listen(proxy.clone()); }
    let menu_proxy = proxy.clone();
    let menu_handler: tray_icon::menu::MenuEventHandler = Arc::new(move |event| {
        let _ = menu_proxy.send_event(AppEvent::Menu(event));
    });
    MenuEvent::set_event_handler(Some(menu_handler.clone()));
    let tray_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = tray_proxy.send_event(AppEvent::Tray(event));
    }));
    let opts = AppOptions {
        demo,
        weather,
        no_egui,
        inspect_window,
        verify_desktop,
        verify_tray,
        verify_rounding,
        verify_scenes,
        verify_thunder,
        real_mode,
        verify_real,
        open_settings,
        verify_cards,
        verify_manager,
        verify_countdowns,
        verify_settings,
        verify_precipitation,
        open_precipitation,
    };
    event_loop.run_app(&mut App::new(opts, proxy, menu_handler)).expect("run");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_and_thunder_have_different_animation_states() {
        assert_ne!(Weather::Rain.scene(), Weather::Thunder.scene());
        let textures = HashMap::new();
        let mut rain = Scene::new(Weather::Rain.scene(), &textures);
        let mut thunder = Scene::new(Weather::Thunder.scene(), &textures);
        assert!(rain.thunder.is_none());
        assert!(thunder.thunder.is_some());
        assert_ne!(rain.background(), thunder.background());
        rain.update(0.1);
        thunder.update(0.1);
        let rain_particles = &rain.particles.as_ref().unwrap().particles;
        let thunder_particles = &thunder.particles.as_ref().unwrap().particles;
        assert!(thunder_particles.len() > rain_particles.len());
        assert!(rain_particles.iter().all(|p| p.vx == 0.0));
        assert!(thunder_particles.iter().all(|p| p.vx < 0.0));
    }
}
