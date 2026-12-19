#![cfg(target_os = "android")]

use crate::{init_shared_engine, shared_engine};
use jni::objects::{JClass, JString};
use jni::sys::{jint, jlong, jstring};
use jni::JNIEnv;
use std::path::PathBuf;
use still_core::schema::{Category, DailyAppUsage};
use still_core::uniffi_bridge::{handle_accessibility_event_json, handle_quiet_guard_action_json};

#[no_mangle]
pub extern "system" fn Java_com_still_wellbeing_StillNativeBridge_nativeInitEngine(
    mut env: JNIEnv,
    _class: JClass,
    state_path: JString,
    date_key: JString,
) {
    let Ok(path_str) = env.get_string(&state_path) else {
        return;
    };
    let Ok(date_str) = env.get_string(&date_key) else {
        return;
    };
    let _ = init_shared_engine(PathBuf::from(path_str.to_string_lossy().as_ref()), date_str.to_string_lossy().as_ref());
}

#[no_mangle]
pub extern "system" fn Java_com_still_wellbeing_StillNativeBridge_nativeOnAccessibilityEvent(
    mut env: JNIEnv,
    _class: JClass,
    event_json: JString,
) -> jstring {
    let fallback = r#"{"action":"None"}"#;
    let response = (|| {
        let engine = shared_engine()?;
        let input = env.get_string(&event_json).ok()?;
        Some(handle_accessibility_event_json(&engine, input.to_string_lossy().as_ref()))
    })()
    .unwrap_or_else(|| fallback.to_string());

    env.new_string(response)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_still_wellbeing_StillNativeBridge_nativeOnQuietGuardAction(
    mut env: JNIEnv,
    _class: JClass,
    action_json: JString,
) {
    if let (Some(engine), Ok(input)) = (shared_engine(), env.get_string(&action_json)) {
        let _ = handle_quiet_guard_action_json(&engine, input.to_string_lossy().as_ref());
    }
}

#[no_mangle]
pub extern "system" fn Java_com_still_wellbeing_StillNativeBridge_nativeRecordYouTubeWatchDelta(
    _env: JNIEnv,
    _class: JClass,
    verdict_code: jint,
    delta_seconds: jint,
    now_ms: jlong,
) {
    if let Some(engine) = shared_engine() {
        let verdict = match verdict_code {
            1 => Category::Productive,
            -1 => Category::Unproductive,
            _ => Category::Neutral,
        };
        engine.record_youtube_watch_delta(verdict, delta_seconds.max(0) as u32, now_ms.max(0) as u64);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_still_wellbeing_StillNativeBridge_nativeSyncUsageSnapshot(
    mut env: JNIEnv,
    _class: JClass,
    date_key: JString,
    usage_json: JString,
) -> jlong {
    let Some(engine) = shared_engine() else {
        return 45_000;
    };
    let Ok(date_str) = env.get_string(&date_key) else {
        return 45_000;
    };
    let Ok(json_str) = env.get_string(&usage_json) else {
        return 45_000;
    };
    let apps: Vec<DailyAppUsage> =
        serde_json::from_str(json_str.to_string_lossy().as_ref()).unwrap_or_default();
    engine.update_today_usage(date_str.to_string_lossy().as_ref(), apps) as jlong
}
