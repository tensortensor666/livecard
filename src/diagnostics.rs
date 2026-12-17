use std::{fs::File, io::Write, sync::OnceLock};

static LOG_FILE: OnceLock<File> = OnceLock::new();

pub(crate) fn initialize() -> Result<(), String> {
    if LOG_FILE.get().is_some() {
        return Ok(());
    }
    let path = crate::weather_data::settings_path().with_file_name("livecard.log");
    std::fs::create_dir_all(path.parent().ok_or("日志路径无效")?).map_err(|e| e.to_string())?;
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
        let previous = path.with_extension("previous.log");
        // 只轮换固定的本应用日志文件；若文件被其他进程短暂占用则跳过本次轮换，避免阻断启动。
        let _ = std::fs::remove_file(&previous);
        let _ = std::fs::rename(&path, previous);
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    writeln!(
        file,
        "\n[{}] LiveCard {} 启动",
        chrono::Local::now().format("%F %T"),
        env!("CARGO_PKG_VERSION")
    )
    .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
        if unsafe { SetStdHandle(STD_ERROR_HANDLE, file.as_raw_handle()) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    // 保持句柄在进程生命周期内有效，避免退出时后台线程或 panic hook 写入已关闭的 STD_ERROR_HANDLE。
    let _ = LOG_FILE.set(file);
    Ok(())
}

pub(crate) fn fatal(message: &str) {
    eprintln!("[fatal] {message}");
    #[cfg(windows)]
    {
        let title: Vec<u16> = "LiveCard · 启动失败"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let body: Vec<u16> =
            format!("{message}\n\n可查看 %APPDATA%\\RainReminder\\livecard.log 获取详细信息。")
                .encode_utf16()
                .chain(Some(0))
                .collect();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                0x10,
            );
        }
    }
}
