use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use egui_winit::State;
use std::sync::Arc;
#[cfg(windows)]
use winit::platform::windows::WindowAttributesExtWindows;
use winit::{dpi::LogicalSize, event::WindowEvent, event_loop::ActiveEventLoop, window::Window};

use crate::location_ui::{Action, LocationDialog};

/// 设置使用独立窗口、输入状态和字体纹理，避免与天气卡片的缩放及绘制互相干扰。
pub(crate) struct SettingsWindow {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    ctx: egui::Context,
    state: State,
    renderer: Renderer,
    pub frames: u64,
    pub last_frame: std::time::Instant,
    verify: bool,
    verification_page: usize,
    pub verified: bool,
    detail: bool,
    pub close_requested: bool,
}

impl SettingsWindow {
    pub fn new(
        el: &ActiveEventLoop,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
    ) -> Result<Self, String> {
        Self::new_kind(el, instance, adapter, device, false)
    }

    pub(crate) fn new_detail(
        el: &ActiveEventLoop,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
    ) -> Result<Self, String> {
        Self::new_kind(el, instance, adapter, device, true)
    }

    fn new_kind(
        el: &ActiveEventLoop,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        detail: bool,
    ) -> Result<Self, String> {
        let attrs = Window::default_attributes()
            .with_title(if detail {
                "天气卡片 · 降水预报"
            } else {
                "天气卡片 · 设置"
            })
            .with_inner_size(if detail {
                if std::env::args().any(|arg| arg == "--verify-precipitation-compact") {
                    LogicalSize::new(480.0, 460.0)
                } else {
                    LogicalSize::new(620.0, 600.0)
                }
            } else if std::env::args().any(|arg| arg == "--verify-settings-compact") {
                LogicalSize::new(680.0, 540.0)
            } else {
                LogicalSize::new(760.0, 680.0)
            })
            .with_min_inner_size(if detail {
                LogicalSize::new(480.0, 460.0)
            } else {
                LogicalSize::new(680.0, 540.0)
            })
            .with_theme(Some(winit::window::Theme::Dark))
            .with_decorations(true)
            .with_transparent(false)
            .with_resizable(true);
        #[cfg(windows)]
        let attrs = attrs.with_skip_taskbar(false);
        let window = Arc::new(
            el.create_window(attrs)
                .map_err(|e| format!("打开设置窗口失败：{e}"))?,
        );
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, WS_CAPTION, WS_EX_APPWINDOW,
                WS_EX_TOOLWINDOW,
            };
            use winit::raw_window_handle::HasWindowHandle;
            if let winit::raw_window_handle::RawWindowHandle::Win32(handle) =
                window.window_handle().map_err(|e| e.to_string())?.as_raw()
            {
                let hwnd = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
                let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
                let extended = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
                let caption = style & WS_CAPTION == WS_CAPTION;
                let taskbar = extended & WS_EX_APPWINDOW != 0 && extended & WS_EX_TOOLWINDOW == 0;
                eprintln!(
                    "[settings] native_titlebar={caption}, taskbar={taskbar}, independent_window=true"
                );
            }
        }
        if let Some(monitor) = window.current_monitor() {
            let origin = monitor.position();
            let size = monitor.size();
            let outer = window.outer_size();
            window.set_outer_position(winit::dpi::PhysicalPosition::new(
                origin.x + size.width.saturating_sub(outer.width) as i32 / 2,
                origin.y + size.height.saturating_sub(outer.height) as i32 / 2,
            ));
        }
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(adapter, size.width, size.height)
            .ok_or("设置窗口图形初始化失败")?;
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        let verify = std::env::args().any(|arg| {
            arg == if detail {
                "--verify-precipitation"
            } else {
                "--verify-settings"
            }
        });
        if verify {
            if !surface
                .get_capabilities(adapter)
                .usages
                .contains(wgpu::TextureUsages::COPY_SRC)
            {
                return Err("设置窗口不支持 GPU 截图验证".into());
            }
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        surface.configure(device, &config);
        let ctx = crate::create_egui_context();
        crate::location_ui::configure_style(&ctx);
        let state = State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        let renderer = Renderer::new(device, config.format, RendererOptions::default());
        window.request_redraw();
        window.focus_window();
        Ok(Self {
            window,
            surface,
            config,
            ctx,
            state,
            renderer,
            frames: 0,
            last_frame: std::time::Instant::now(),
            verify,
            verification_page: 0,
            verified: false,
            detail,
            close_requested: false,
        })
    }

    pub fn on_event(&mut self, event: &WindowEvent, device: &wgpu::Device) {
        let response = self.state.on_window_event(&self.window, event);
        // 重绘事件本身不能再请求重绘，否则会绕过帧率限制形成忙循环。
        if response.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            self.window.request_redraw();
        }
        if let WindowEvent::Resized(size) = event {
            if size.width > 0 && size.height > 0 {
                self.config.width = size.width;
                self.config.height = size.height;
                self.surface.configure(device, &self.config);
                self.window.request_redraw();
            }
        }
    }

    pub fn draw(
        &mut self,
        form: &mut LocationDialog,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Action> {
        self.draw_frame(form, None, device, queue)
    }

    pub(crate) fn draw_detail(
        &mut self,
        details: &crate::precipitation_ui::Details,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        self.draw_frame(&mut LocationDialog::default(), Some(details), device, queue);
    }

    fn draw_frame(
        &mut self,
        form: &mut LocationDialog,
        details: Option<&crate::precipitation_ui::Details>,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Action> {
        self.last_frame = std::time::Instant::now();
        if self.verify
            && !self.detail
            && self.frames == 0
            && std::env::args().any(|arg| arg == "--verify-settings-states")
        {
            form.show_settings(&crate::weather_data::Settings {
                location: Some(crate::weather_data::Location {
                    latitude: 22.5,
                    longitude: 113.0,
                    place: "界面验证".into(),
                }),
                notifications: crate::notifications::NotificationConfig {
                    daily: std::env::args().any(|arg| arg == "--verify-settings-daily"),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 || self.window.is_minimized() == Some(true) {
            return None;
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => {
                self.surface.configure(device, &self.config);
                self.window.request_redraw();
                return None;
            }
        };
        let mut action = None;
        let output = self
            .ctx
            .run_ui(self.state.take_egui_input(&self.window), |ctx| {
                if let Some(details) = details {
                    self.close_requested =
                        crate::precipitation_ui::draw(ctx, details, chrono::Utc::now().timestamp());
                } else {
                    action = form.draw(ctx);
                }
            });
        self.state
            .handle_platform_output(&self.window, output.platform_output);
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen = ScreenDescriptor {
            size_in_pixels: [size.width, size.height],
            pixels_per_point: output.pixels_per_point,
        };
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.renderer.update_texture(device, queue, *id, delta);
            }
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("settings"),
        });
        let callbacks = self
            .renderer
            .update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let view = frame.texture.create_view(&Default::default());
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("settings"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.08,
                            g: 0.08,
                            b: 0.08,
                            a: 1.0,
                        }),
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
        queue.submit(
            callbacks
                .into_iter()
                .chain(std::iter::once(encoder.finish())),
        );
        if self.verify && self.detail && !self.verified && self.frames >= 6 {
            let details = details.expect("降水验证数据");
            let case = std::env::args()
                .find_map(|arg| arg.strip_prefix("--detail-case=").map(str::to_owned))
                .unwrap_or_else(|| "rain".into());
            capture(
                &frame.texture,
                device,
                queue,
                &format!(
                    "verified-precipitation-{case}{}{}.png",
                    if std::env::args().any(|arg| arg == "--verify-precipitation-compact") {
                        "-compact"
                    } else {
                        ""
                    },
                    if std::env::args().any(|arg| arg == "--verify-precipitation-info") {
                        "-info"
                    } else {
                        ""
                    }
                ),
            );
            self.verified = true;
            println!("降水详情 GPU 验证通过：{case}，摘要、趋势、时间、来源与有效范围，独立窗口");
            if case == "missing" || case == "expired" {
                assert!(details.series(chrono::Utc::now().timestamp()).is_none());
            }
        }
        if self.verify && !self.detail && !self.verified && self.frames >= 6 && self.frames % 4 == 2
        {
            let states = std::env::args().any(|arg| arg == "--verify-settings-states");
            let name = [
                "weather",
                "location",
                "updates",
                "notifications",
                "notifications-dirty",
                "notifications-success",
                "notifications-error",
            ][self.verification_page];
            let suffix = if std::env::args().any(|arg| arg == "--verify-settings-compact") {
                "-compact"
            } else {
                ""
            };
            capture(
                &frame.texture,
                device,
                queue,
                &format!("verified-settings-{name}{suffix}.png"),
            );
            self.verification_page += 1;
            if self.verification_page == if states { 7 } else { 4 } {
                self.verified = true;
                println!(
                    "设置界面渲染验证通过：天气服务、位置管理、更新频率、通知设置，四个页面已保存 GPU 截图"
                );
                if states {
                    println!(
                        "通知界面状态验证通过：修改后可保存，测试成功/失败就地反馈，不改变保存状态"
                    );
                }
            } else {
                if self.verification_page < 4 {
                    form.page = [
                        crate::location_ui::SettingsPage::Weather,
                        crate::location_ui::SettingsPage::Location,
                        crate::location_ui::SettingsPage::Updates,
                        crate::location_ui::SettingsPage::Notifications,
                    ][self.verification_page];
                } else if self.verification_page == 4 {
                    assert!(!form.has_changes(), "刚打开的设置被错误标为已修改");
                    form.notifications.rain = !form.notifications.rain;
                    assert!(form.has_changes(), "通知开关修改未触发保存状态");
                } else if self.verification_page == 5 {
                    form.notifications.rain = !form.notifications.rain;
                    form.notification_feedback =
                        Some(Ok("测试已提交。若未弹出，请检查 Windows 通知设置。".into()));
                    assert!(!form.has_changes(), "测试成功反馈错误地改变了设置");
                } else if self.verification_page == 6 {
                    form.notification_feedback = Some(Err(
                        "Windows 已关闭应用通知，请在系统通知设置中允许 LiveCard。".into(),
                    ));
                    assert!(!form.has_changes(), "测试失败反馈错误地改变了设置");
                }
            }
        }
        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        self.window.pre_present_notify();
        queue.present(frame);
        self.frames += 1;
        action
    }
}

fn capture(texture: &wgpu::Texture, device: &wgpu::Device, queue: &wgpu::Queue, path: &str) {
    let size = texture.size();
    let row_bytes = size.width * 4;
    let padded_row =
        row_bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("settings-screenshot"),
        size: (padded_row * size.height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(size.height),
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(5)),
        })
        .expect("等待设置截图 GPU 回读");
    receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("设置截图回调")
        .expect("设置截图映射");
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .expect("读取设置截图像素");
    let mut rgba = Vec::with_capacity((row_bytes * size.height) as usize);
    for row in mapped.chunks_exact(padded_row as usize) {
        rgba.extend_from_slice(&row[..row_bytes as usize]);
    }
    if matches!(
        texture.format(),
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    ) {
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
    }
    image::save_buffer(
        path,
        &rgba,
        size.width,
        size.height,
        image::ColorType::Rgba8,
    )
    .expect("保存设置截图");
}
