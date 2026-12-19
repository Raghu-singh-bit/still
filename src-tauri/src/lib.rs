#[cfg(target_os = "android")]
pub mod jni_bridge;

use once_cell::sync::OnceCell;
use std::path::PathBuf;
use std::sync::Arc;
use still_core::analytics::{AnalyticsSummary, Timeframe};
use still_core::schema::{Category, PomodoroConfig, ShortFormPlatform, StillState};
use still_core::timer::{FocusLabel, TimerSnapshot};
use still_core::StillEngine;
use tauri::Manager;

static SHARED_ENGINE: OnceCell<Arc<StillEngine>> = OnceCell::new();

pub fn init_shared_engine(state_path: PathBuf, date_key: &str) -> Arc<StillEngine> {
    SHARED_ENGINE
        .get_or_init(|| Arc::new(StillEngine::open(state_path, date_key)))
        .clone()
}

pub fn shared_engine() -> Option<Arc<StillEngine>> {
    SHARED_ENGINE.get().cloned()
}

fn current_date_key_fallback() -> String {
    // Fallback ISO key; Android/UI passes local calendar date on sync.
    "2026-12-19".to_string()
}

#[tauri::command]
fn get_state(engine: tauri::State<'_, Arc<StillEngine>>) -> StillState {
    engine.snapshot_state()
}

#[tauri::command]
fn get_analytics(
    engine: tauri::State<'_, Arc<StillEngine>>,
    timeframe: Timeframe,
) -> AnalyticsSummary {
    engine.analytics(timeframe)
}

#[tauri::command]
fn set_youtube_flags(
    engine: tauri::State<'_, Arc<StillEngine>>,
    auto_classify: bool,
    keep_study_past_limit: bool,
    quiet_study_mode: bool,
    silent_nudge_only: bool,
) -> StillState {
    engine.set_youtube_flags(
        auto_classify,
        keep_study_past_limit,
        quiet_study_mode,
        silent_nudge_only,
    );
    engine.snapshot_state()
}

#[tauri::command]
fn add_youtube_whitelist(engine: tauri::State<'_, Arc<StillEngine>>, channel: String) -> StillState {
    engine.add_youtube_whitelist(&channel);
    engine.snapshot_state()
}

#[tauri::command]
fn remove_youtube_whitelist(
    engine: tauri::State<'_, Arc<StillEngine>>,
    channel: String,
) -> StillState {
    engine.remove_youtube_whitelist(&channel);
    engine.snapshot_state()
}

#[tauri::command]
fn set_short_form_rule(
    engine: tauri::State<'_, Arc<StillEngine>>,
    platform: ShortFormPlatform,
    enabled: bool,
    limit_minutes: u16,
) -> StillState {
    engine.set_short_form_rule(platform, enabled, limit_minutes);
    engine.snapshot_state()
}

#[tauri::command]
fn upsert_app_limit(
    engine: tauri::State<'_, Arc<StillEngine>>,
    package_name: String,
    app_label: String,
    daily_limit_minutes: u16,
) -> StillState {
    engine.upsert_app_limit(&package_name, &app_label, daily_limit_minutes);
    engine.snapshot_state()
}

#[tauri::command]
fn remove_app_limit(
    engine: tauri::State<'_, Arc<StillEngine>>,
    package_name: String,
) -> StillState {
    engine.remove_app_limit(&package_name);
    engine.snapshot_state()
}

#[tauri::command]
fn set_app_category(
    engine: tauri::State<'_, Arc<StillEngine>>,
    package_name: String,
    category: Category,
) -> StillState {
    engine.set_app_category(&package_name, category);
    engine.snapshot_state()
}

#[tauri::command]
fn set_timer_strict_lock(engine: tauri::State<'_, Arc<StillEngine>>, enabled: bool) -> StillState {
    engine.set_timer_strict_lock(enabled);
    engine.snapshot_state()
}

#[tauri::command]
fn update_pomodoro_config(
    engine: tauri::State<'_, Arc<StillEngine>>,
    config: PomodoroConfig,
) -> StillState {
    engine.update_pomodoro_config(config);
    engine.snapshot_state()
}

#[tauri::command]
fn start_pomodoro(engine: tauri::State<'_, Arc<StillEngine>>, label: FocusLabel) -> TimerSnapshot {
    engine.start_pomodoro(label)
}

#[tauri::command]
fn start_focus_countdown(
    engine: tauri::State<'_, Arc<StillEngine>>,
    minutes: u16,
    label: FocusLabel,
) -> TimerSnapshot {
    engine.start_focus_countdown(minutes, label)
}

#[tauri::command]
fn start_focus_stopwatch(
    engine: tauri::State<'_, Arc<StillEngine>>,
    label: FocusLabel,
) -> TimerSnapshot {
    engine.start_focus_stopwatch(label)
}

#[tauri::command]
fn tick_timer(
    engine: tauri::State<'_, Arc<StillEngine>>,
    delta_secs: u32,
) -> (bool, TimerSnapshot) {
    engine.tick_timer(delta_secs)
}

#[tauri::command]
fn skip_timer_phase(engine: tauri::State<'_, Arc<StillEngine>>) -> TimerSnapshot {
    engine.skip_timer_phase()
}

#[tauri::command]
fn end_timer_session(
    engine: tauri::State<'_, Arc<StillEngine>>,
    held_ms: u64,
) -> Result<TimerSnapshot, String> {
    engine.end_timer_session(held_ms).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_timer_snapshot(engine: tauri::State<'_, Arc<StillEngine>>) -> TimerSnapshot {
    engine.timer_snapshot()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let engine = init_shared_engine(data_dir.join("still_state.json"), &current_date_key_fallback());
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_analytics,
            set_youtube_flags,
            add_youtube_whitelist,
            remove_youtube_whitelist,
            set_short_form_rule,
            upsert_app_limit,
            remove_app_limit,
            set_app_category,
            set_timer_strict_lock,
            update_pomodoro_config,
            start_pomodoro,
            start_focus_countdown,
            start_focus_stopwatch,
            tick_timer,
            skip_timer_phase,
            end_timer_session,
            get_timer_snapshot,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Still");
}
