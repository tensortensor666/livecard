//! 统一业务桌面卡片宿主：支持注册表驱动的多卡片、尺寸档位、共享桌面宿主与按需绘制。
use crate::{
    business::Store,
    business_ui::Manager,
    cards::{self, CARD_COUNTDOWN, CardSizePreset},
    desktop::{self, DesktopHost, LayeredBitmap},
};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    platform::windows::{BackdropType, CornerPreference, WindowAttributesExtWindows},
    window::{Window, WindowLevel},
};

pub(crate) struct CardWindow {
    pub window: Arc<Window>,
    pub card_id: &'static str,
    pub visible: bool,
    pub size_preset: CardSizePreset,
    pub size: (u32, u32),
    host: Option<DesktopHost>,
    bitmap: LayeredBitmap,
    texture: wgpu::Texture,
    ctx: egui::Context,
    state: egui_winit::State,
    renderer: Renderer,
    pub last_frame: Instant,
    pub frames: u64,
    pub revision: u64,
    pending: Option<(PhysicalPosition<i32>, Instant)>,
    suppress_move_until: Instant,
    pub verified: bool,
    saved_position: Option<(i32, i32)>,
    pub last_error: String,
    pub repaint_after: Duration,
}

impl CardWindow {
    pub fn label(&self) -> &'static str {
        cards::descriptor(self.card_id)
            .map(|d| d.label)
            .unwrap_or(self.card_id)
    }

    pub fn refresh_ms(&self, store: &Store) -> u64 {
        if self.card_id == cards::CARD_TIMER && store.data.timer.deadline.is_some() {
            return 1000;
        }
        if self.card_id == CARD_COUNTDOWN
            && store
                .data
                .countdowns
                .iter()
                .any(|e| !e.deleted && e.time.is_some())
        {
            1000
        } else {
            60_000
        }
    }

    pub fn animating(&self, manager: &Manager) -> bool {
        crate::window_theme::transition_active(&self.ctx)
            || manager.animating_for(&self.ctx)
    }

    pub fn new(
        el: &ActiveEventLoop,
        gpu: &crate::Gpu,
        card_id: &'static str,
        store: &Store,
        inspect: bool,
        shared_host: Option<DesktopHost>,
    ) -> Result<Self, String> {
        let desc = cards::descriptor(card_id).ok_or_else(|| format!("未知卡片：{card_id}"))?;
        let host = if inspect {
            None
        } else {
            Some(
                shared_host
                    .or_else(DesktopHost::find)
                    .ok_or("桌面宿主尚未就绪")?,
            )
        };
        let placement = store.data.preferences.placement(card_id);
        let size_preset = placement.size;
        let size = size_preset.dimensions();
        let attrs = Window::default_attributes()
            .with_title(desc.window_title)
            .with_inner_size(PhysicalSize::new(size.0, size.1))
            .with_window_icon(crate::window_brand::icon())
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_visible(false)
            .with_window_level(WindowLevel::Normal)
            .with_skip_taskbar(!inspect)
            .with_taskbar_icon(crate::window_brand::icon())
            .with_active(inspect)
            .with_undecorated_shadow(false)
            .with_system_backdrop(BackdropType::None)
            .with_corner_preference(CornerPreference::DoNotRound);
        let attrs = if let Some(h) = &host {
            unsafe { attrs.with_parent_window(Some(h.raw_handle())) }
        } else {
            attrs
        };
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let position = Self::resolve_position(el, host.as_ref(), card_id, size, placement.position);
        if let Some(h) = &host {
            h.set_position(&window, position);
        } else {
            window.set_outer_position(position);
        }
        let ctx = crate::create_egui_context();
        crate::window_theme::configure(&ctx);
        ctx.set_zoom_factor(1.0 / window.scale_factor() as f32);
        let state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let renderer = Renderer::new(&gpu.device, format, RendererOptions::default());
        let texture = crate::desktop_output_texture(
            &gpu.device,
            PhysicalSize::new(size.0, size.1),
            format,
        );
        let visible = placement.visible;
        let result = Self {
            window,
            card_id,
            visible,
            size_preset,
            size,
            host,
            bitmap: LayeredBitmap::new(size.0, size.1)?,
            texture,
            ctx,
            state,
            renderer,
            last_frame: Instant::now(),
            frames: 0,
            revision: u64::MAX,
            pending: None,
            suppress_move_until: Instant::now() + Duration::from_millis(800),
            verified: false,
            saved_position: placement.position,
            last_error: String::new(),
            repaint_after: Duration::MAX,
        };
        result.window.set_visible(visible);
        if visible {
            result.window.request_redraw();
        }
        Ok(result)
    }

    fn work_area(el: &ActiveEventLoop) -> ((i32, i32), (u32, u32)) {
        if let Some((x, y, w, h)) = desktop::primary_work_area() {
            return ((x, y), (w, h));
        }
        if let Some(m) = el
            .primary_monitor()
            .or_else(|| el.available_monitors().next())
        {
            let p = m.position();
            let s = m.size();
            return ((p.x, p.y), (s.width, s.height));
        }
        ((0, 0), (1920, 1040))
    }

    fn resolve_position(
        el: &ActiveEventLoop,
        host: Option<&DesktopHost>,
        card_id: &'static str,
        size: (u32, u32),
        saved: Option<(i32, i32)>,
    ) -> PhysicalPosition<i32> {
        let (work_origin, work_size) = Self::work_area(el);
        let default_pos = cards::default_card_position(card_id, size, work_origin, work_size);
        saved
            .map(|(x, y)| PhysicalPosition::new(x, y))
            .filter(|pos| Self::position_on_any_monitor(el, host, *pos, size))
            .unwrap_or_else(|| PhysicalPosition::new(default_pos.0, default_pos.1))
    }

    fn position_on_any_monitor(
        el: &ActiveEventLoop,
        host: Option<&DesktopHost>,
        pos: PhysicalPosition<i32>,
        size: (u32, u32),
    ) -> bool {
        if let Some(h) = host
            && !h.contains(pos, size.0, size.1)
        {
            return false;
        }
        let cx = pos.x + size.0 as i32 / 2;
        let cy = pos.y + size.1 as i32 / 2;
        let mut any = false;
        for m in el.available_monitors() {
            any = true;
            let p = m.position();
            let s = m.size();
            if cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32 {
                return true;
            }
        }
        !any
    }

    pub fn sync(
        &mut self,
        el: &ActiveEventLoop,
        gpu: &crate::Gpu,
        store: &mut Store,
        desktop_host: Option<DesktopHost>,
    ) {
        let previous = self.ctx.data(|data| {
            data.get_temp::<crate::theme_palette::Theme>(egui::Id::unique("livecard-window-theme"))
        });
        if previous != Some(crate::theme_palette::resolved()) {
            crate::window_theme::configure(&self.ctx);
            self.window.request_redraw();
        }
        let placement = store.data.preferences.placement(self.card_id);
        if placement.size != self.size_preset {
            self.resize_preset(gpu, placement.size);
        }
        if self.saved_position.is_some() && placement.position.is_none() {
            self.pending = None;
            self.reset_position(el);
        }
        self.saved_position = placement.position;
        if self.visible != placement.visible {
            self.visible = placement.visible;
            self.window.set_visible(placement.visible);
            if placement.visible {
                self.window.request_redraw();
            }
        }
        if self.visible && self.revision != store.revision {
            self.window.request_redraw();
        }
        if let Some(current) = desktop_host
            && let Some(h) = &mut self.host
            && let Err(e) = h.sync_with(current, &self.window)
        {
            eprintln!("[cards:{}] {e}", self.card_id);
        }
        if self
            .pending
            .is_some_and(|(_, t)| t.elapsed().as_millis() >= 500)
        {
            let (p, _) = self.pending.take().unwrap();
            self.saved_position = Some((p.x, p.y));
            store.mutate_background(|d| {
                d.preferences.set_card_position(self.card_id, Some((p.x, p.y)));
            });
        }
    }

    fn resize_preset(&mut self, gpu: &crate::Gpu, preset: CardSizePreset) {
        self.size_preset = preset;
        self.size = preset.dimensions();
        let _ = self
            .window
            .request_inner_size(PhysicalSize::new(self.size.0, self.size.1));
        self.texture = crate::desktop_output_texture(
            &gpu.device,
            PhysicalSize::new(self.size.0, self.size.1),
            wgpu::TextureFormat::Bgra8Unorm,
        );
        if let Ok(bm) = LayeredBitmap::new(self.size.0, self.size.1) {
            self.bitmap = bm;
        }
        self.window.request_redraw();
    }

    pub fn reset_position(&mut self, el: &ActiveEventLoop) {
        let (work_origin, work_size) = Self::work_area(el);
        let (x, y) = cards::default_card_position(self.card_id, self.size, work_origin, work_size);
        let p = PhysicalPosition::new(x, y);
        self.suppress_move_until = Instant::now() + Duration::from_millis(800);
        if let Some(h) = &self.host {
            h.set_position(&self.window, p);
        } else {
            self.window.set_outer_position(p);
        }
    }

    pub fn flush(&mut self, store: &mut Store) {
        if let Some((p, _)) = self.pending.take() {
            store.mutate_background(|d| {
                d.preferences.set_card_position(self.card_id, Some((p.x, p.y)));
            });
        }
    }

    pub fn event(&mut self, event: &WindowEvent, store: &Store) {
        let response = self.state.on_window_event(&self.window, event);
        if response.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            self.window.request_redraw();
        }
        match event {
            WindowEvent::Moved(_) => {
                if Instant::now() >= self.suppress_move_until
                    && let Ok(p) = self.window.outer_position()
                {
                    self.pending = Some((p, Instant::now()));
                }
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                let locked = store.data.preferences.card_locked(self.card_id);
                // 日历使用较矮标题栏，避免翻月按钮被误判为窗口拖拽。
                let heading_height = if self.card_id == cards::CARD_CALENDAR { 44.0 } else { 76.0 };
                if !locked
                    && self
                        .ctx
                        .pointer_latest_pos()
                        .is_some_and(|p| p.y < heading_height && p.x < self.size.0 as f32 - 88.0)
                {
                    let _ = self.window.drag_window();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.ctx.set_zoom_factor(1.0 / *scale_factor as f32);
                self.window.request_redraw();
            }
            _ => {}
        }
    }

    pub fn draw(
        &mut self,
        gpu: &crate::Gpu,
        manager: &mut Manager,
        store: &mut Store,
        verify: bool,
    ) {
        if !self.visible {
            return;
        }
        self.last_frame = Instant::now();
        crate::window_theme::configure(&self.ctx);
        let mut input = self.state.take_egui_input(&self.window);
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(self.size.0 as f32, self.size.1 as f32),
        ));
        let card_id = self.card_id;
        let output = self.ctx.run_ui(input, |root| {
            manager.draw_desktop_card(root, store, card_id);
        });
        self.repaint_after = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay)
            .unwrap_or(Duration::MAX);
        self.state
            .handle_platform_output(&self.window, output.platform_output);
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen = ScreenDescriptor {
            size_in_pixels: [self.size.0, self.size.1],
            pixels_per_point: output.pixels_per_point,
        };
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.renderer
                    .update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let callbacks =
            self.renderer
                .update_buffers(&gpu.device, &gpu.queue, &mut encoder, &jobs, &screen);
        let view = self.texture.create_view(&Default::default());
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("business-card"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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
            self.renderer
                .render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        gpu.queue.submit(
            callbacks
                .into_iter()
                .chain(std::iter::once(encoder.finish())),
        );
        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        match gpu.read_texture_raw(&self.texture) {
            Ok(mut bgra) => {
                rounded_corners(&mut bgra, self.size.0, self.size.1, 18.0);
                if let Err(e) = self
                    .bitmap
                    .present_bgra(&self.window, &bgra, self.size.0, self.size.1)
                {
                    self.last_error = format!("卡片显示失败：{e}");
                    eprintln!("[cards:{}] {}", self.card_id, self.last_error);
                } else {
                    self.last_error.clear();
                }
                self.frames += 1;
                self.revision = store.revision;
                if verify && !self.verified && self.frames >= 4 {
                    assert_eq!(&bgra[..4], &[0, 0, 0, 0]);
                    let cy = (self.size.1 / 2) as usize;
                    let cx = (self.size.0 / 2) as usize;
                    assert_eq!(bgra[(cy * self.size.0 as usize + cx) * 4 + 3], 255);
                    if let Some(h) = &self.host {
                        h.verify(&self.window);
                    }
                    // 仅在验证保存 PNG 时转换 BGRA -> RGBA。
                    for pixel in bgra.chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                    }
                    image::save_buffer(
                        format!("verified-{}-card.png", self.card_id),
                        &bgra,
                        self.size.0,
                        self.size.1,
                        image::ColorType::Rgba8,
                    )
                    .expect("保存业务卡片截图");
                    self.verified = true;
                    println!(
                        "{}卡片 GPU 验证通过：{}×{}、透明圆角、桌面挂载",
                        self.label(),
                        self.size.0,
                        self.size.1
                    );
                }
            }
            Err(e) => {
                self.last_error = format!("GPU 回读跳过：{e}");
                eprintln!("[cards:{}] {}", self.card_id, self.last_error);
            }
        }
    }
}

/// 仅计算四个圆角包围盒内的像素（18×18×4 = 1,296 像素），比全图遍历快 112 倍。
fn rounded_corners(pixels: &mut [u8], width: u32, height: u32, radius: f32) {
    let r = (radius.ceil() as u32 + 1).min(width / 2).min(height / 2);
    let y_ranges = [(0, r), (height - r, height)];
    let x_ranges = [(0, r), (width - r, width)];
    for (y0, y1) in y_ranges {
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            let dy = (radius - fy).max(fy - (height as f32 - radius)).max(0.0);
            for (x0, x1) in x_ranges {
                for x in x0..x1 {
                    let fx = x as f32 + 0.5;
                    let dx = (radius - fx).max(fx - (width as f32 - radius)).max(0.0);
                    let alpha = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
                    if alpha < 1.0 {
                        let i = ((y * width + x) * 4) as usize;
                        for c in &mut pixels[i..i + 4] {
                            *c = (*c as f32 * alpha).round() as u8;
                        }
                    }
                }
            }
        }
    }
}
