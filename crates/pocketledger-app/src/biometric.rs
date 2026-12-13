#[cfg(target_os = "android")]
use crate::android_bridge;

#[cfg(target_os = "ios")]
mod ios_ffi {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int};

    extern "C" {
        pub fn pocketledger_ios_biometric_available() -> c_int;
        pub fn pocketledger_ios_authenticate(
            reason_utf8: *const c_char,
            err_buf: *mut c_char,
            err_buf_len: c_int,
        ) -> c_int;
    }

    pub fn is_available() -> bool {
        unsafe { pocketledger_ios_biometric_available() != 0 }
    }

    pub fn authenticate(reason: &str) -> Result<(), String> {
        let c_reason =
            CString::new(reason).unwrap_or_else(|_| CString::new("Unlock PocketLedger").unwrap());
        let mut buf = [0u8; 256];
        let ok = unsafe {
            pocketledger_ios_authenticate(
                c_reason.as_ptr(),
                buf.as_mut_ptr() as *mut c_char,
                buf.len() as c_int,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            let msg = unsafe { CStr::from_ptr(buf.as_ptr() as *const c_char) }
                .to_string_lossy()
                .trim()
                .to_string();
            Err(if msg.is_empty() {
                "Biometric authentication failed.".to_string()
            } else {
                msg
            })
        }
    }
}

#[cfg(target_os = "android")]
pub fn is_available(android_app: Option<&slint::android::AndroidApp>) -> bool {
    android_app
        .and_then(|app| android_bridge::check_biometric_availability(app).ok())
        .unwrap_or(false)
}

#[cfg(target_os = "ios")]
pub fn is_available(_: Option<&()>) -> bool {
    ios_ffi::is_available()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn is_available(_: Option<&()>) -> bool {
    false
}

#[cfg(target_os = "android")]
pub fn authenticate_blocking(
    android_app: Option<&slint::android::AndroidApp>,
    profile_name: &str,
) -> Result<(), String> {
    let app = android_app.ok_or_else(|| "Android window unavailable.".to_string())?;
    let subtitle = format!("Unlock profile \"{profile_name}\"");
    android_bridge::authenticate_biometric(app, "Unlock PocketLedger", &subtitle)
}

#[cfg(target_os = "ios")]
pub fn authenticate_blocking(_: Option<&()>, profile_name: &str) -> Result<(), String> {
    let reason = format!("Unlock PocketLedger profile \"{profile_name}\"");
    ios_ffi::authenticate(&reason)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn authenticate_blocking(_: Option<&()>, _profile_name: &str) -> Result<(), String> {
    Err("Biometric unlock is available on Android and iOS devices.".to_string())
}
