use std::sync::OnceLock;
use winit::window::{Icon, Window};

pub(crate) fn icon() -> Option<Icon> {
    static ICON: OnceLock<Option<Icon>> = OnceLock::new();
    ICON.get_or_init(|| {
        let image = image::load_from_memory(include_bytes!("../assets/app.png"))
            .ok()?
            .into_rgba8();
        let (width, height) = image.dimensions();
        Icon::from_rgba(image.into_raw(), width, height).ok()
    })
    .clone()
}

#[cfg(windows)]
pub(crate) fn apply(window: &Window) {
    use winit::{
        platform::windows::WindowExtWindows,
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
    };
    window.set_window_icon(icon());
    window.set_taskbar_icon(icon());
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get();
    let palette = crate::theme_palette::palette();
    window.set_theme(Some(if palette.dark {
        winit::window::Theme::Dark
    } else {
        winit::window::Theme::Light
    }));
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const u32, size: u32) -> i32;
    }
    // Windows 11 支持自定义标题与边框颜色，Windows 10 保留系统深色回退。
    for (attribute, value) in [
        (20, u32::from(palette.dark)),
        (35, palette.caption_rgb()),
        (36, palette.text_rgb()),
        (34, palette.caption_rgb()),
    ] {
        let result = unsafe { DwmSetWindowAttribute(hwnd, attribute, &value, 4) };
        if result < 0 {
            eprintln!("[brand] Windows 不支持标题栏属性 {attribute}，使用系统深色样式");
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn apply(window: &Window) {
    window.set_window_icon(icon());
}

#[cfg(windows)]
pub(crate) fn verify(window: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, ICON_BIG, ICON_SMALL, IMAGE_ICON, LoadImageW, SendMessageW, WM_GETICON,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = window.window_handle().expect("验证窗口句柄").as_raw()
    else {
        panic!("缺少 Windows 窗口句柄");
    };
    let hwnd = handle.hwnd.get();
    assert_ne!(
        unsafe { SendMessageW(hwnd as _, WM_GETICON, ICON_SMALL as usize, 0) },
        0,
        "标题栏小图标缺失"
    );
    assert_ne!(
        unsafe { SendMessageW(hwnd as _, WM_GETICON, ICON_BIG as usize, 0) },
        0,
        "任务栏大图标缺失"
    );
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(hwnd: isize, attribute: u32, value: *mut u32, size: u32) -> i32;
    }
    let mut color = 0;
    let result = unsafe { DwmGetWindowAttribute(hwnd, 35, &mut color, 4) };
    if result >= 0 {
        assert_eq!(
            color,
            crate::theme_palette::palette().caption_rgb(),
            "标题栏颜色未统一"
        );
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> windows_sys::Win32::Foundation::HINSTANCE;
    }
    #[allow(clippy::manual_dangling_ptr)]
    let executable_icon = unsafe {
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            1usize as *const u16,
            IMAGE_ICON,
            32,
            32,
            0,
        )
    };
    assert!(!executable_icon.is_null(), "EXE 内置图标资源缺失");
    unsafe {
        DestroyIcon(executable_icon);
    }
    println!("窗口品牌验证通过：标题栏小图标、任务栏大图标、统一标题栏颜色（系统支持时）");
}

#[cfg(not(windows))]
pub(crate) fn verify(_window: &Window) {}

pub(crate) fn sync(window: &Window, applied: &mut Option<crate::theme_palette::Theme>) {
    let theme = crate::theme_palette::resolved();
    if *applied != Some(theme) {
        apply(window);
        *applied = Some(theme);
    }
}

/// 验证时捕获本应用的完整窗口，包含系统标题栏。不会读取其他应用。
#[cfg(windows)]
pub(crate) fn capture_frame(window: &Window, path: &str) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
        },
        UI::WindowsAndMessaging::GetWindowRect,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) =
        window.window_handle().map_err(|e| e.to_string())?.as_raw()
    else {
        return Err("缺少原生窗口句柄".into());
    };
    let hwnd = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrintWindow(
            hwnd: windows_sys::Win32::Foundation::HWND,
            dc: windows_sys::Win32::Graphics::Gdi::HDC,
            flags: u32,
        ) -> i32;
    }
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
            return Err("原生窗口尺寸无效".into());
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return Err("无法创建截图 DC".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            return Err("无法创建原生截图位图".into());
        }
        let previous = SelectObject(dc, bitmap);
        let result = if PrintWindow(hwnd, dc, 2) == 0 {
            Err("Windows 无法捕获完整应用窗口".into())
        } else {
            let raw =
                std::slice::from_raw_parts(bits as *const u8, width as usize * height as usize * 4);
            let mut rgba = Vec::with_capacity(raw.len());
            for pixel in raw.chunks_exact(4) {
                rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
            image::save_buffer(
                path,
                &rgba,
                width as u32,
                height as u32,
                image::ColorType::Rgba8,
            )
            .map_err(|e| e.to_string())
        };
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        result
    }
}

#[cfg(not(windows))]
pub(crate) fn capture_frame(_window: &Window, _path: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn application_icon_has_transparent_corners_and_multiple_windows_sizes() {
        let image = image::load_from_memory(include_bytes!("../assets/app.png"))
            .unwrap()
            .into_rgba8();
        assert_eq!(image.dimensions(), (256, 256));
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert!(super::icon().is_some());
        let ico = include_bytes!("../assets/app.ico");
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert!(u16::from_le_bytes([ico[4], ico[5]]) >= 8);
    }
}
