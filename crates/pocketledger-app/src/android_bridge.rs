#![allow(deprecated)]

use jni::objects::{JClassLoader, JString, LoaderContext};
use jni::{bind_java_type, Env, JavaVM};
use slint::android::AndroidApp;

bind_java_type! {
    AndroidActivity => "android.app.Activity",
    methods {
        fn get_class_loader() -> JClassLoader,
    }
}

bind_java_type! {
    ExportHelper => "com.pocketledger.app.ExportHelper",
    type_map = {
        AndroidActivity => "android.app.Activity",
    },
    methods {
        static fn share_and_save_file {
            name = "shareAndSaveFile",
            sig = (activity: AndroidActivity, file_name: JString, mime_type: JString, content: JString) -> JString,
        },
        static fn is_system_dark_mode {
            name = "isSystemDarkMode",
            sig = (activity: AndroidActivity) -> JString,
        },
    }
}

bind_java_type! {
    BiometricHelper => "com.pocketledger.app.BiometricHelper",
    type_map = {
        AndroidActivity => "android.app.Activity",
    },
    methods {
        static fn check_availability {
            name = "checkAvailability",
            sig = (activity: AndroidActivity) -> JString,
        },
        static fn authenticate_blocking {
            name = "authenticateBlocking",
            sig = (activity: AndroidActivity, title: JString, subtitle: JString) -> JString,
        },
    }
}

fn with_activity_env<R, F>(app: &AndroidApp, context_label: &str, f: F) -> Result<R, String>
where
    F: FnOnce(&mut Env<'_>, &AndroidActivity<'_>, &LoaderContext<'_, '_>) -> Result<R, jni::errors::Error>,
{
    let jvm = JavaVM::singleton()
        .unwrap_or_else(|_| unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) });

    jvm.attach_current_thread(|env| -> Result<R, jni::errors::Error> {
        let activity_ptr = app.activity_as_ptr().cast();
        let activity =
            unsafe { env.as_cast_raw::<jni::refs::Global<AndroidActivity>>(&activity_ptr)? };
        let loader = activity.get_class_loader(env)?;
        let loader_ctx = LoaderContext::Loader(&loader);
        f(env, activity.as_ref(), &loader_ctx)
    })
    .map_err(|e: jni::errors::Error| format!("{context_label}: {e}"))
}

pub fn share_and_save_file(
    app: &AndroidApp,
    file_name: &str,
    mime_type: &str,
    content: &str,
) -> Result<String, String> {
    with_activity_env(app, "Android share error", |env, activity, loader_ctx| {
        let _ = ExportHelperAPI::get(env, loader_ctx)?;
        let j_name = JString::new(env, file_name)?;
        let j_mime = JString::new(env, mime_type)?;
        let j_content = JString::new(env, content)?;
        let result =
            ExportHelper::share_and_save_file(env, activity, &j_name, &j_mime, &j_content)?;
        if result.is_null() {
            Ok("Opened Share Sheet.".to_string())
        } else {
            Ok(result.to_string())
        }
    })
}

pub fn is_system_dark_mode(app: &AndroidApp) -> Result<bool, String> {
    with_activity_env(app, "Android theme query error", |env, activity, loader_ctx| {
        let _ = ExportHelperAPI::get(env, loader_ctx)?;
        let result = ExportHelper::is_system_dark_mode(env, activity)?;
        Ok(!result.is_null() && result.to_string() == "DARK")
    })
}

pub fn check_biometric_availability(app: &AndroidApp) -> Result<bool, String> {
    with_activity_env(app, "Android biometric check error", |env, activity, loader_ctx| {
        let _ = BiometricHelperAPI::get(env, loader_ctx)?;
        let result = BiometricHelper::check_availability(env, activity)?;
        Ok(!result.is_null() && result.to_string() == "OK")
    })
}

pub fn authenticate_biometric(
    app: &AndroidApp,
    title: &str,
    subtitle: &str,
) -> Result<(), String> {
    let status = with_activity_env(app, "Android biometric error", |env, activity, loader_ctx| {
        let _ = BiometricHelperAPI::get(env, loader_ctx)?;
        let j_title = JString::new(env, title)?;
        let j_subtitle = JString::new(env, subtitle)?;
        let result =
            BiometricHelper::authenticate_blocking(env, activity, &j_title, &j_subtitle)?;
        if result.is_null() {
            Ok("Biometric authentication failed.".to_string())
        } else {
            Ok(result.to_string())
        }
    })?;

    if status == "OK" {
        Ok(())
    } else {
        Err(status)
    }
}
