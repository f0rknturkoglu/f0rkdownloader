//! Win32 yardımcıları: tek örnek kilidi, pencereyi tepsiye gizleme/geri getirme,
//! bildirim kimliği (AUMID) kaydı ve alt süreçleri uygulamayla birlikte sonlandıran job object.

use std::path::Path;
use std::sync::OnceLock;
use tracing::warn;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
};
use windows::core::{HSTRING, w};

/// Bildirimlerde ve Başlat menüsü kısayolunda kullanılan uygulama kimliği.
pub const APP_USER_MODEL_ID: &str = "ForkDownloader.App";
pub const APP_DISPLAY_NAME: &str = "ForkDownloader";
/// GPUI'nin Windows pencere sınıfı adı; ikinci örnek mevcut pencereyi bununla bulur.
const GPUI_WINDOW_CLASS: windows::core::PCWSTR = w!("Zed::Window");

/// Süreç ömrü boyunca tutulan tek örnek mutex'i.
pub struct SingleInstanceGuard(HANDLE);

// HANDLE yalnızca süreç sonunda kapatılır; iş parçacıkları arası taşınması güvenlidir.
unsafe impl Send for SingleInstanceGuard {}
unsafe impl Sync for SingleInstanceGuard {}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Uygulamanın ilk örneğiyse kilidi döndürür; başka bir örnek çalışıyorsa `None`.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    let handle = unsafe { CreateMutexW(None, true, w!("Local\\ForkDownloader.SingleInstance")) };
    match handle {
        Ok(h) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(h);
                }
                None
            } else {
                Some(SingleInstanceGuard(h))
            }
        }
        // Mutex oluşturulamazsa uygulamayı engelleme.
        Err(err) => {
            warn!(%err, "Tek örnek kilidi oluşturulamadı");
            Some(SingleInstanceGuard(HANDLE::default()))
        }
    }
}

/// Çalışan örneğin penceresini (tepsiye gizlenmiş olsa bile) öne getirir.
pub fn activate_existing_instance() -> bool {
    let title = HSTRING::from(APP_DISPLAY_NAME);
    match unsafe { FindWindowW(GPUI_WINDOW_CLASS, &title) } {
        Ok(hwnd) if !hwnd.is_invalid() => {
            show_window(hwnd.0 as isize);
            true
        }
        _ => false,
    }
}

/// GPUI penceresinin Win32 tanıtıcısını döndürür.
pub fn window_hwnd(window: &gpui_kit::Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

pub fn hide_window(hwnd: isize) {
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), SW_HIDE);
    }
}

pub fn show_window(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Bildirimlerin "Windows PowerShell" yerine uygulama adı ve ikonuyla görünmesi için
/// `HKCU\Software\Classes\AppUserModelId\<AUMID>` altına ad ve ikon yolunu yazar.
pub fn register_notification_identity(icon_png: &[u8], data_dir: &Path) {
    let icon_path = data_dir.join("icon.png");
    if let Err(err) = std::fs::create_dir_all(data_dir)
        .and_then(|_| std::fs::write(&icon_path, icon_png))
    {
        warn!(%err, "Bildirim ikonu yazılamadı");
    }
    let key_path = format!(r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}");
    let result = windows_registry::CURRENT_USER.create(key_path).and_then(|key| {
        key.set_string("DisplayName", APP_DISPLAY_NAME)?;
        key.set_string("IconUri", icon_path.to_string_lossy().as_ref())?;
        key.set_string("IconBackgroundColor", "FFE0245E")
    });
    if let Err(err) = result {
        warn!(%err, "Bildirim kimliği kaydedilemedi");
    }
}

/// Uygulama kapanınca (çökme dahil) içine atanan alt süreçleri de sonlandıran job object.
fn kill_on_close_job() -> Option<isize> {
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(job.0 as isize)
    })
}

/// Alt süreci uygulamanın job object'ine bağlar.
pub fn bind_child_to_app(child: &tokio::process::Child) {
    let (Some(job), Some(raw)) = (kill_on_close_job(), child.raw_handle()) else {
        return;
    };
    unsafe {
        if let Err(err) = AssignProcessToJobObject(HANDLE(job as *mut _), HANDLE(raw)) {
            warn!(%err, "Alt süreç job object'e atanamadı");
        }
    }
}
