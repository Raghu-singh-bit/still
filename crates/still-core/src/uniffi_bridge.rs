use crate::blocker::BlockerAction;
use crate::schema::{Category, ShortFormPlatform};
use crate::StillEngine;
use serde::{Deserialize, Serialize};

/// Event payload sent from thin Kotlin `StillAccessibilityService` into Rust `still-core`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "PascalCase")]
pub enum NativeAccessibilityEvent {
    ForegroundChanged {
        package_name: String,
        app_label: String,
        now_ms: u64,
    },
    YouTubeWatchPage {
        package_name: String,
        legacy_channel: Option<String>,
        legacy_title: Option<String>,
        node_strings: Vec<String>,
        now_ms: u64,
    },
    ShortFormDetected {
        platform: ShortFormPlatform,
        delta_seconds: u32,
        now_ms: u64,
    },
    ScreenOff {
        now_ms: u64,
    },
    ScreenOn {
        now_ms: u64,
    },
}

/// Overlay action dispatched from `LockOverlayActivity` back into Rust `still-core`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "PascalCase")]
pub enum QuietGuardUserAction {
    BackToStudy,
    MarkChannelProductive { channel: String },
    AllowFiveMinutes { video_key: String, now_ms: u64 },
}

/// Handles a JSON-serialized `NativeAccessibilityEvent` and returns a JSON-serialized `BlockerAction`.
pub fn handle_accessibility_event_json(engine: &StillEngine, event_json: &str) -> String {
    let parsed: Result<NativeAccessibilityEvent, _> = serde_json::from_str(event_json);
    let action = match parsed {
        Ok(NativeAccessibilityEvent::ForegroundChanged {
            package_name,
            app_label,
            now_ms,
        }) => engine.on_foreground_changed(&package_name, &app_label, now_ms),
        Ok(NativeAccessibilityEvent::YouTubeWatchPage {
            package_name,
            legacy_channel,
            legacy_title,
            node_strings,
            now_ms,
        }) => engine.on_youtube_watch_page(
            &package_name,
            legacy_channel.as_deref(),
            legacy_title.as_deref(),
            &node_strings,
            now_ms,
        ),
        Ok(NativeAccessibilityEvent::ShortFormDetected {
            platform,
            delta_seconds,
            now_ms,
        }) => engine.on_short_form_tick(platform, delta_seconds, now_ms),
        Ok(NativeAccessibilityEvent::ScreenOff { now_ms }) => {
            engine.on_screen_off(now_ms);
            BlockerAction::None
        }
        Ok(NativeAccessibilityEvent::ScreenOn { .. }) => {
            engine.on_screen_on();
            BlockerAction::None
        }
        Err(_) => BlockerAction::None,
    };

    serde_json::to_string(&action).unwrap_or_else(|_| r#"{"action":"None"}"#.to_string())
}

/// Handles a Quiet Guard overlay button action from Kotlin.
pub fn handle_quiet_guard_action_json(engine: &StillEngine, action_json: &str) -> Result<(), String> {
    let parsed: QuietGuardUserAction =
        serde_json::from_str(action_json).map_err(|e| e.to_string())?;
    match parsed {
        QuietGuardUserAction::BackToStudy => {
            engine.invalidate_youtube_cache();
        }
        QuietGuardUserAction::MarkChannelProductive { channel } => {
            engine.add_youtube_whitelist(&channel);
        }
        QuietGuardUserAction::AllowFiveMinutes { video_key, now_ms } => {
            engine.snooze_youtube_video(&video_key, now_ms);
        }
    }
    Ok(())
}

/// Helper for Kotlin/UI to retag an app's `P / N / U` category.
pub fn set_app_category_from_code(engine: &StillEngine, package_name: &str, code: &str) {
    let category = match code {
        "P" | "Productive" => Category::Productive,
        "U" | "Unproductive" => Category::Unproductive,
        _ => Category::Neutral,
    };
    engine.set_app_category(package_name, category);
}
