#![allow(deprecated)]

use jni::objects::{JClassLoader, JString, LoaderContext};
use jni::{bind_java_type, JavaVM};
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
    }
}

pub fn share_and_save_file(
    app: &AndroidApp,
    file_name: &str,
    mime_type: &str,
    content: &str,
) -> Result<String, String> {
    let jvm = JavaVM::singleton()
        .unwrap_or_else(|_| unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) });

    jvm.attach_current_thread(|env| -> Result<String, jni::errors::Error> {
        let activity_ptr = app.activity_as_ptr().cast();
        let activity =
            unsafe { env.as_cast_raw::<jni::refs::Global<AndroidActivity>>(&activity_ptr)? };
        let loader = activity.get_class_loader(env)?;
        let loader_ctx = LoaderContext::Loader(&loader);
        let _ = ExportHelperAPI::get(env, &loader_ctx)?;
        let j_name = JString::new(env, file_name)?;
        let j_mime = JString::new(env, mime_type)?;
        let j_content = JString::new(env, content)?;
        let result = ExportHelper::share_and_save_file(
            env,
            activity.as_ref(),
            &j_name,
            &j_mime,
            &j_content,
        )?;
        if result.is_null() {
            Ok("Opened Share Sheet.".to_string())
        } else {
            Ok(result.to_string())
        }
    })
    .map_err(|e: jni::errors::Error| format!("Android share error: {e}"))
}

#[allow(dead_code)]
pub fn share_and_save_csv(
    app: &AndroidApp,
    file_name: &str,
    csv_content: &str,
) -> Result<String, String> {
    share_and_save_file(app, file_name, "text/csv", csv_content)
}
