use crate::schema::{Category, PermissionHealth, ShortFormPlatform};

/// Cross-platform OS abstraction so `still-core` compiles cleanly for:
/// - Android (via thin Kotlin AccessibilityService / AudioManager / WindowManager)
/// - Linux Wayland / Hyprland (`hyprctl` activewindow + `playerctl` + layer-shell overlay)
/// - Windows 10/11 (UI Automation + Win32 `GetForegroundWindow` + SMTC media pause)
pub trait PlatformHooks: Send + Sync {
    fn current_foreground_app(&self) -> Option<String>;
    fn check_permissions(&self) -> PermissionHealth;
    fn pause_media(&self);
    fn stop_media_and_close_miniplayer(&self);
    fn resume_media(&self);
    fn exit_short_form_feed(&self, platform: ShortFormPlatform, toast_message: &str);
    fn show_quiet_guard_overlay(&self, channel: &str, title: &str, verdict: Category, silent_nudge: bool);
    fn show_app_limit_warning_banner(&self, app_label: &str, used_minutes: u32, limit_minutes: u16);
    fn show_app_limit_lock_screen(&self, package_name: &str, app_label: &str, limit_minutes: u16);
}

/// No-op desktop / test harness implementation used in unit tests and headless builds.
#[derive(Debug, Default)]
pub struct NoopPlatformHooks;

impl PlatformHooks for NoopPlatformHooks {
    fn current_foreground_app(&self) -> Option<String> {
        None
    }

    fn check_permissions(&self) -> PermissionHealth {
        PermissionHealth::default()
    }

    fn pause_media(&self) {}
    fn stop_media_and_close_miniplayer(&self) {}
    fn resume_media(&self) {}
    fn exit_short_form_feed(&self, _platform: ShortFormPlatform, _toast_message: &str) {}
    fn show_quiet_guard_overlay(&self, _channel: &str, _title: &str, _verdict: Category, _silent_nudge: bool) {}
    fn show_app_limit_warning_banner(&self, _app_label: &str, _used_minutes: u32, _limit_minutes: u16) {}
    fn show_app_limit_lock_screen(&self, _package_name: &str, _app_label: &str, _limit_minutes: u16) {}
}
