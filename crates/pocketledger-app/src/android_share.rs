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
        static fn share_and_save_csv {
            name = "shareAndSaveCsv",
            sig = (activity: AndroidActivity, file_name: JString, csv_content: JString) -> JString,
        },
    }
}

pub fn share_and_save_csv(
    app: &AndroidApp,
    file_name: &str,
    csv_content: &str,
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
        let j_csv = JString::new(env, csv_content)?;
        let result = ExportHelper::share_and_save_csv(env, activity.as_ref(), &j_name, &j_csv)?;
        if result.is_null() {
            Ok("Opened Share Sheet.".to_string())
        } else {
            Ok(result.to_string())
        }
    })
    .map_err(|e: jni::errors::Error| format!("Android share error: {e}"))
}
