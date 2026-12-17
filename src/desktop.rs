//! Windows 桌面上的可交互子窗口，避免被“显示桌面”当作应用窗口收起。
use std::{num::NonZeroIsize, ptr};
use serde::{Deserialize, Serialize};
use winit::{dpi::PhysicalPosition, raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle}, window::Window};
use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, LPARAM, POINT, RECT, SIZE, SetLastError},
    Graphics::Gdi::{ScreenToClient, CreateCompatibleDC, CreateDIBSection, DeleteDC,
        DeleteObject, SelectObject, GetDC, ReleaseDC, GetPixel, HDC, HBITMAP, HGDIOBJ, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, BLENDFUNCTION, AC_SRC_OVER, AC_SRC_ALPHA},
    UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GetClassNameW, GetClientRect, GetParent,
        GetWindowLongW, GetWindowRect, HWND_TOP, IsWindow, IsWindowVisible,
        SetParent, SetWindowPos, SetWindowLongW, SystemParametersInfoW, UpdateLayeredWindow, ULW_ALPHA,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_CHILD, WS_EX_APPWINDOW,
        WS_EX_TOPMOST, WS_EX_LAYERED, WS_POPUP,
    },
};

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

fn class_name(window: HWND) -> String {
    let mut name = [0u16; 256];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

fn hwnd(window: &Window) -> HWND {
    match window.window_handle().expect("窗口句柄").as_raw() {
        RawWindowHandle::Win32(handle) => handle.hwnd.get() as HWND,
        _ => unreachable!("Windows 窗口句柄"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DesktopHost { parent: HWND }

pub(crate) fn primary_work_area() -> Option<(i32, i32, u32, u32)> {
    const SPI_GETWORKAREA: u32 = 0x0030;
    let mut rect = RECT::default();
    if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 0) } != 0 {
        let w = (rect.right - rect.left).max(0) as u32;
        let h = (rect.bottom - rect.top).max(0) as u32;
        if w > 0 && h > 0 {
            return Some((rect.left, rect.top, w, h));
        }
    }
    None
}

impl DesktopHost {
    pub(crate) fn find() -> Option<Self> {
        unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
            let class = class_name(window);
            if matches!(class.as_str(), "Progman" | "WorkerW") && unsafe { IsWindowVisible(window) } != 0 {
                let view = unsafe { FindWindowExW(window, ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), ptr::null()) };
                if !view.is_null() {
                    // Windows 11 的图标视图单独合成，会盖住宿主的其他子窗口。
                    // 将卡片放进图标视图内部，成为桌面内容的一部分。
                    let icons = unsafe { FindWindowExW(view, ptr::null_mut(), wide("SysListView32").as_ptr(), ptr::null()) };
                    unsafe { *(data as *mut HWND) = if icons.is_null() { view } else { icons }; }
                    return 0;
                }
            }
            1
        }
        let mut parent: HWND = ptr::null_mut();
        unsafe { EnumWindows(Some(visit), &mut parent as *mut HWND as LPARAM); }
        (!parent.is_null()).then_some(Self { parent })
    }

    pub(crate) fn raw_handle(&self) -> RawWindowHandle {
        RawWindowHandle::Win32(Win32WindowHandle::new(NonZeroIsize::new(self.parent as isize).expect("桌面宿主")))
    }

    pub(crate) fn set_position(&self, window: &Window, position: PhysicalPosition<i32>) {
        let mut point = POINT { x: position.x, y: position.y };
        if unsafe { ScreenToClient(self.parent, &mut point) } != 0 {
            window.set_outer_position(PhysicalPosition::new(point.x, point.y));
        }
    }

    pub(crate) fn contains(&self, position: PhysicalPosition<i32>, width: u32, height: u32) -> bool {
        let mut point = POINT { x: position.x, y: position.y };
        let mut rect = RECT::default();
        unsafe {
            ScreenToClient(self.parent, &mut point) != 0 && GetClientRect(self.parent, &mut rect) != 0
                && point.x >= rect.left && point.y >= rect.top
                && i64::from(point.x) + i64::from(width) <= i64::from(rect.right)
                && i64::from(point.y) + i64::from(height) <= i64::from(rect.bottom)
        }
    }

    pub(crate) fn show_above_icons(&self, window: &Window) {
        // HWND_TOP 只调整桌面内部的子窗口顺序，不把桌面提升到其他应用之上。
        unsafe { SetWindowPos(hwnd(window), HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    }

    pub(crate) fn sync_with(&mut self, current: Self, window: &Window) -> Result<(), String> {
        let handle = hwnd(window);
        if unsafe { IsWindow(handle) } == 0 { return Ok(()); }
        if unsafe { GetParent(handle) } != current.parent {
            let mut rect = RECT::default();
            let got_rect = unsafe { GetWindowRect(handle, &mut rect) } != 0;
            unsafe {
                SetLastError(0);
                let previous = SetParent(handle, current.parent);
                let error = GetLastError();
                if previous.is_null() && error != 0 {
                    return Err(format!("重新挂载桌面失败：{}", std::io::Error::from_raw_os_error(error as i32)));
                }
            }
            *self = current;
            if got_rect {
                self.set_position(window, PhysicalPosition::new(rect.left, rect.top));
            }
        }
        self.show_above_icons(window);
        Ok(())
    }

    pub(crate) fn verify(&self, window: &Window) {
        let handle = hwnd(window);
        unsafe {
            assert_eq!(GetParent(handle), self.parent, "卡片未挂载桌面");
            assert!(matches!(class_name(self.parent).as_str(), "SysListView32" | "SHELLDLL_DefView"));
            let style = GetWindowLongW(handle, -16) as u32;
            let extended = GetWindowLongW(handle, -20) as u32;
            assert_ne!(style & WS_CHILD, 0, "卡片仍是独立应用窗口");
            assert_eq!(style & WS_POPUP, 0);
            assert_eq!(extended & (WS_EX_TOPMOST | WS_EX_APPWINDOW), 0);
            assert_ne!(extended & WS_EX_LAYERED, 0, "桌面卡片未启用透明合成");
            assert_ne!(IsWindowVisible(handle), 0);
        }
    }
}

/// Windows 不支持对子窗口建立 DirectComposition 目标。GPU 保留全部动画绘制，
/// 仅将最终的小尺寸预乘 alpha 帧交给分层子窗口显示。
pub(crate) struct LayeredBitmap {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl LayeredBitmap {
    pub(crate) fn new(width: u32, height: u32) -> Result<Self, String> {
        let mut result = Self { dc: ptr::null_mut(), bitmap: ptr::null_mut(), previous: ptr::null_mut(),
            bits: ptr::null_mut(), width, height };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32, biHeight: -(height as i32), biPlanes: 1,
                biBitCount: 32, biCompression: BI_RGB, ..Default::default()
            }, ..Default::default()
        };
        unsafe {
            result.dc = CreateCompatibleDC(ptr::null_mut());
            if result.dc.is_null() { return Err(std::io::Error::last_os_error().to_string()); }
            result.bitmap = CreateDIBSection(result.dc, &info, DIB_RGB_COLORS,
                &mut result.bits as *mut *mut u8 as *mut *mut std::ffi::c_void, ptr::null_mut(), 0);
            if result.bitmap.is_null() || result.bits.is_null() { return Err(std::io::Error::last_os_error().to_string()); }
            result.previous = SelectObject(result.dc, result.bitmap);
        }
        Ok(result)
    }

    pub(crate) fn present(&mut self, window: &Window, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
        self.present_pixels(window, rgba, width, height, false)
    }

    pub(crate) fn present_bgra(&mut self, window: &Window, bgra: &[u8], width: u32, height: u32) -> Result<(), String> {
        self.present_pixels(window, bgra, width, height, true)
    }

    fn present_pixels(&mut self, window: &Window, pixels: &[u8], width: u32, height: u32, is_bgra: bool) -> Result<(), String> {
        if width == 0 || height == 0 { return Ok(()); }
        if (self.width, self.height) != (width, height) { *self = Self::new(width, height)?; }
        if pixels.len() != (width as usize * height as usize * 4) { return Err("桌面帧大小不匹配".into()); }
        let handle = hwnd(window);
        unsafe {
            let extended = GetWindowLongW(handle, -20) as u32;
            if extended & WS_EX_LAYERED == 0 { SetWindowLongW(handle, -20, (extended | WS_EX_LAYERED) as i32); }
            let target = std::slice::from_raw_parts_mut(self.bits, pixels.len());
            if is_bgra {
                target.copy_from_slice(pixels);
            } else {
                for (destination, source) in target.chunks_exact_mut(4).zip(pixels.chunks_exact(4)) {
                    destination.copy_from_slice(&[source[2], source[1], source[0], source[3]]);
                }
            }
            let size = SIZE { cx: width as i32, cy: height as i32 };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0,
                SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            if UpdateLayeredWindow(handle, ptr::null_mut(), ptr::null(), &size,
                self.dc, &origin, 0, &blend, ULW_ALPHA) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
        Ok(())
    }
}

impl Drop for LayeredBitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() { SelectObject(self.dc, self.previous); }
            if !self.bitmap.is_null() { DeleteObject(self.bitmap); }
            if !self.dc.is_null() { DeleteDC(self.dc); }
        }
    }
}

/// 核对屏幕上实际显示的颜色，而不是仅检查 IsWindowVisible 或离屏纹理。
/// 调用此验证前应显示桌面，避免其他应用窗口覆盖采样点。
pub(crate) fn verify_screen(window: &Window, rgba: &[u8], width: u32, height: u32) {
    let position = window.outer_position().expect("卡片屏幕位置");
    let mut matched = 0;
    let mut sampled = 0;
    unsafe {
        let screen = GetDC(ptr::null_mut());
        assert!(!screen.is_null(), "获取屏幕像素失败");
        for y in (24..height - 24).step_by(16) {
            for x in (24..width - 24).step_by(16) {
                let index = ((y * width + x) * 4) as usize;
                if rgba[index + 3] != 255 { continue; }
                let color = GetPixel(screen, position.x + x as i32, position.y + y as i32);
                let actual = [color as u8, (color >> 8) as u8, (color >> 16) as u8];
                sampled += 1;
                if actual.iter().zip(&rgba[index..index + 3]).all(|(a, b)| a.abs_diff(*b) <= 20) {
                    matched += 1;
                }
            }
        }
        ReleaseDC(ptr::null_mut(), screen);
    }
    assert!(sampled > 100 && matched * 4 >= sampled * 3,
        "卡片没有在屏幕上实际显示：匹配 {matched}/{sampled}，请显示桌面并确认未被其他窗口覆盖");
    println!("桌面屏幕像素核对通过：实际屏幕与 GPU 卡片匹配 {matched}/{sampled}");
}

#[derive(Serialize, Deserialize)]
struct Position { x: i32, y: i32 }

fn position_path() -> std::path::PathBuf {
    crate::weather_data::settings_path().with_file_name("widget-position.json")
}

pub(crate) fn saved_position() -> Option<PhysicalPosition<i32>> {
    let value: Position = serde_json::from_slice(&std::fs::read(position_path()).ok()?).ok()?;
    Some(PhysicalPosition::new(value.x, value.y))
}

pub(crate) fn save_position(position: PhysicalPosition<i32>) -> Result<(), String> {
    let path = position_path();
    let bytes = serde_json::to_vec_pretty(&Position { x: position.x, y: position.y }).map_err(|e| e.to_string())?;
    crate::weather_data::atomic_write(&path, &bytes)
}
