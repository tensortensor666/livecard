#[cfg(windows)]
mod windows {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path, ptr};
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    };

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
    const VALUE_NAME: &str = "RainReminderLiveCard";

    fn wide(text: &OsStr) -> Vec<u16> { text.encode_wide().chain(Some(0)).collect() }
    fn failure(code: u32) -> String { format!("开机启动设置失败：{}", std::io::Error::from_raw_os_error(code as i32)) }

    struct Key(HKEY);
    impl Drop for Key { fn drop(&mut self) { unsafe { RegCloseKey(self.0); } } }

    fn open(path: &str, access: u32, create: bool) -> Result<Option<Key>, String> {
        let path = wide(OsStr::new(path));
        let mut handle = ptr::null_mut();
        let result = unsafe {
            if create {
                RegCreateKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, ptr::null(), REG_OPTION_NON_VOLATILE,
                    access, ptr::null(), &mut handle, ptr::null_mut())
            } else { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut handle) }
        };
        match result { ERROR_SUCCESS => Ok(Some(Key(handle))), ERROR_FILE_NOT_FOUND => Ok(None), _ => Err(failure(result)) }
    }

    #[derive(Clone)]
    struct Value { kind: u32, bytes: Vec<u8> }

    fn read(path: &str, name: &str) -> Result<Option<Value>, String> {
        let Some(key) = open(path, KEY_QUERY_VALUE, false)? else { return Ok(None); };
        let name = wide(OsStr::new(name));
        let mut kind = 0;
        let mut size = 0;
        let result = unsafe { RegQueryValueExW(key.0, name.as_ptr(), ptr::null(), &mut kind, ptr::null_mut(), &mut size) };
        if result == ERROR_FILE_NOT_FOUND { return Ok(None); }
        if result != ERROR_SUCCESS { return Err(failure(result)); }
        let mut bytes = vec![0; size as usize];
        let result = unsafe { RegQueryValueExW(key.0, name.as_ptr(), ptr::null(), &mut kind, bytes.as_mut_ptr(), &mut size) };
        if result != ERROR_SUCCESS { return Err(failure(result)); }
        bytes.truncate(size as usize);
        Ok(Some(Value { kind, bytes }))
    }

    fn write(path: &str, name: &str, value: Option<&Value>) -> Result<(), String> {
        let Some(key) = open(path, KEY_SET_VALUE, value.is_some())? else { return Ok(()); };
        let name = wide(OsStr::new(name));
        let result = unsafe {
            if let Some(value) = value {
                RegSetValueExW(key.0, name.as_ptr(), 0, value.kind, value.bytes.as_ptr(), value.bytes.len() as u32)
            } else { RegDeleteValueW(key.0, name.as_ptr()) }
        };
        if result == ERROR_SUCCESS || (value.is_none() && result == ERROR_FILE_NOT_FOUND) { Ok(()) } else { Err(failure(result)) }
    }

    fn command(exe: &Path) -> Result<Value, String> {
        let path: Vec<u16> = exe.as_os_str().encode_wide().collect();
        if path.is_empty() || path.iter().any(|c| *c == 0 || *c == 34) { return Err("程序路径无效，无法设置开机启动".into()); }
        let mut text = vec![34];
        text.extend(path);
        text.extend("\" --autostart".encode_utf16());
        if text.len() > 260 { return Err("程序路径过长，无法设置开机启动".into()); }
        text.push(0);
        Ok(Value { kind: REG_SZ, bytes: text.into_iter().flat_map(u16::to_le_bytes).collect() })
    }

    struct Registration { name: String }
    impl Registration {
        fn enabled(&self) -> Result<bool, String> {
            let expected = command(&std::env::current_exe().map_err(|e| e.to_string())?)?;
            let Some(value) = read(RUN_KEY, &self.name)? else { return Ok(false); };
            if value.kind != REG_SZ || value.bytes != expected.bytes { return Ok(false); }
            let approved = read(APPROVED_KEY, &self.name)?;
            // 任务管理器禁用启动项时，Run 项仍然存在，但 StartupApproved 为禁用状态。
            Ok(!approved.is_some_and(|value| value.kind == REG_BINARY && matches!(value.bytes.first(), Some(3 | 7))))
        }

        fn set_enabled(&self, enabled: bool) -> Result<(), String> {
            let previous = read(RUN_KEY, &self.name)?;
            let target = if enabled { Some(command(&std::env::current_exe().map_err(|e| e.to_string())?)?) } else { None };
            write(RUN_KEY, &self.name, target.as_ref())?;
            if let Err(error) = write(APPROVED_KEY, &self.name, None) {
                write(RUN_KEY, &self.name, previous.as_ref())?;
                return Err(error);
            }
            Ok(())
        }
    }

    pub(crate) fn is_enabled() -> Result<bool, String> { Registration { name: VALUE_NAME.into() }.enabled() }
    pub(crate) fn set_enabled(enabled: bool) -> Result<(), String> { Registration { name: VALUE_NAME.into() }.set_enabled(enabled) }

    pub(crate) fn verify() -> Result<(), String> {
        let registration = Registration { name: format!("RainReminderLiveCardVerify_{}", std::process::id()) };
        if read(RUN_KEY, &registration.name)?.is_some() || read(APPROVED_KEY, &registration.name)?.is_some() {
            return Err("验证项已存在，取消验证以保留原值".into());
        }
        struct Cleanup<'a>(&'a Registration);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let _ = write(RUN_KEY, &self.0.name, None);
                let _ = write(APPROVED_KEY, &self.0.name, None);
            }
        }
        let _cleanup = Cleanup(&registration);
        assert!(!registration.enabled()?);
        registration.set_enabled(true)?;
        assert!(registration.enabled()?);
        registration.set_enabled(true)?;
        assert!(registration.enabled()?);
        write(APPROVED_KEY, &registration.name, Some(&Value { kind: REG_BINARY, bytes: vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] }))?;
        assert!(!registration.enabled()?);
        registration.set_enabled(true)?;
        assert!(registration.enabled()?);
        registration.set_enabled(false)?;
        registration.set_enabled(false)?;
        assert!(!registration.enabled()?);
        assert!(read(RUN_KEY, &registration.name)?.is_none());
        assert!(read(APPROVED_KEY, &registration.name)?.is_none());
        println!("开机启动验证通过：启用、重复启用、识别系统禁用、恢复启用、取消及清理；原启动设置未改动");
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn startup_command_quotes_unicode_paths_and_uses_real_weather() {
            let value = command(Path::new("C:\\天气 小组件\\livecard.exe")).unwrap();
            let text: Vec<u16> = value.bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
            assert_eq!(String::from_utf16(&text[..text.len() - 1]).unwrap(), "\"C:\\天气 小组件\\livecard.exe\" --autostart");
            assert_eq!(text.last(), Some(&0));
            assert!(command(Path::new("C:\\bad\"path.exe")).is_err());
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::{is_enabled, set_enabled, verify};

#[cfg(not(windows))]
pub(crate) fn is_enabled() -> Result<bool, String> { Ok(false) }
#[cfg(not(windows))]
pub(crate) fn set_enabled(_enabled: bool) -> Result<(), String> { Err("开机启动选项仅支持 Windows".into()) }
#[cfg(not(windows))]
pub(crate) fn verify() -> Result<(), String> { Err("开机启动验证仅支持 Windows".into()) }
