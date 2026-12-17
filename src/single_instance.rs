#[cfg(windows)]
mod platform {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread::JoinHandle,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject},
    };

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    pub(crate) struct Instance {
        _mutex: Handle,
        event: Handle,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Instance {
        pub(crate) fn acquire(name: &str) -> Result<Option<Self>, String> {
            let event_name: Vec<u16> = format!("Local\\{name}.Show")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let mutex_name: Vec<u16> = format!("Local\\{name}.Instance")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let event =
                Handle(unsafe { CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr()) });
            if event.0.is_null() {
                return Err(format!(
                    "创建唤醒事件失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
            let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            if mutex.is_null() {
                return Err(format!(
                    "检查运行实例失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            let mutex = Handle(mutex);
            if existed {
                if unsafe { SetEvent(event.0) } == 0 {
                    return Err(format!(
                        "唤醒已有卡片失败：{}",
                        std::io::Error::last_os_error()
                    ));
                }
                return Ok(None);
            }
            Ok(Some(Self {
                _mutex: mutex,
                event,
                stop: Arc::new(AtomicBool::new(false)),
                thread: None,
            }))
        }

        pub(crate) fn listen(&mut self, proxy: winit::event_loop::EventLoopProxy<crate::AppEvent>) {
            if self.thread.is_some() {
                return;
            }
            let event = self.event.0 as usize;
            let stop = self.stop.clone();
            self.thread = Some(std::thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    // 使用无限等待，Drop 时通过 SetEvent 唤醒退出，避免空闲 4Hz 轮询。
                    if unsafe { WaitForSingleObject(event as HANDLE, u32::MAX) } == 0
                        && !stop.load(Ordering::Acquire)
                        && proxy.send_event(crate::AppEvent::Show).is_err()
                    {
                        break;
                    }
                }
            }));
        }
    }
    impl Drop for Instance {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            unsafe {
                SetEvent(self.event.0);
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    pub(crate) fn verify() -> Result<(), String> {
        let name = format!("RainReminder.LiveCard.Verify.{}", std::process::id());
        let first = Instance::acquire(&name)?.ok_or("无法获得测试实例")?;
        assert!(Instance::acquire(&name)?.is_none());
        assert_eq!(unsafe { WaitForSingleObject(first.event.0, 1000) }, 0);
        drop(first);
        assert!(Instance::acquire(&name)?.is_some());
        println!("单实例验证通过：首次启动、重复启动唤醒、退出后重新启动");
        Ok(())
    }
}
#[cfg(windows)]
pub(crate) use platform::{Instance, verify};
