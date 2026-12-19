use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const APP_VERSION_NAME: &str = "v1.0";
pub const APP_VERSION_CODE: u32 = 10;

/// Supported YouTube packages (Official + ReVanced + RVX).
pub const YOUTUBE_PACKAGES: [&str; 3] = [
    "com.google.android.youtube",
    "app.revanced.android.youtube",
    "app.rvx.android.youtube",
];

/// Packages eligible for `TYPE_WINDOW_CONTENT_CHANGED` inspection.
pub const CONTENT_INSPECTED_PACKAGES: [&str; 5] = [
    "com.google.android.youtube",
    "app.revanced.android.youtube",
    "app.rvx.android.youtube",
    "com.instagram.android",
    "com.snapchat.android",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Category {
    Productive,
    Neutral,
    Unproductive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ShortFormPlatform {
    YouTubeShorts,
    InstagramReels,
    SnapchatSpotlight,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortFormRule {
    pub enabled: bool,
    /// Daily allowance in minutes (0 = Strict instant block, up to 30m).
    pub daily_limit_minutes: u16,
    /// Seconds consumed today (buffered in RAM, flushed every <= 30s).
    pub used_seconds_today: u32,
}

impl ShortFormRule {
    pub fn strict() -> Self {
        Self {
            enabled: true,
            daily_limit_minutes: 0,
            used_seconds_today: 0,
        }
    }

    pub fn limit_seconds(&self) -> u32 {
        (self.daily_limit_minutes as u32) * 60
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YouTubeGuardConfig {
    pub auto_classify: bool,
    pub keep_study_channels_past_limit: bool,
    /// Pauses Neutral / unclassified videos after 550ms during Quiet Study.
    pub quiet_study_mode: bool,
    /// Shows a non-blocking calm nudge banner instead of full OLED overlay.
    pub silent_nudge_only: bool,
    /// Pre-normalized channel names / handles (lowercased, '@' stripped).
    pub whitelist: Vec<String>,
    /// Pre-normalized channel names / handles (lowercased, '@' stripped).
    pub blacklist: Vec<String>,
    /// Today's accumulated Study YouTube seconds.
    pub study_yt_seconds_today: u32,
    /// Today's accumulated Distracting YouTube seconds.
    pub distracting_yt_seconds_today: u32,
    /// Last detected channel name and verdict for Blockers tab live readout.
    pub last_detected_channel: Option<String>,
    pub last_detected_title: Option<String>,
    pub last_detected_verdict: Option<Category>,
}

impl Default for YouTubeGuardConfig {
    fn default() -> Self {
        Self {
            auto_classify: true,
            keep_study_channels_past_limit: true,
            quiet_study_mode: false,
            silent_nudge_only: false,
            whitelist: vec![
                "3blue1brown".to_string(),
                "physicswallah".to_string(),
                "jonhoo".to_string(),
                "mitocw".to_string(),
            ],
            blacklist: Vec::new(),
            study_yt_seconds_today: 0,
            distracting_yt_seconds_today: 0,
            last_detected_channel: None,
            last_detected_title: None,
            last_detected_verdict: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLimit {
    pub package_name: String,
    pub app_label: String,
    /// Daily cap in minutes.
    pub daily_limit_minutes: u16,
    /// Whether the 80% amber warning banner was already shown today.
    pub warned_80_today: bool,
}

impl AppLimit {
    pub fn limit_seconds(&self) -> u32 {
        (self.daily_limit_minutes as u32) * 60
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyAppUsage {
    pub package_name: String,
    pub app_label: String,
    pub seconds: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyUsageSnapshot {
    /// ISO date key `YYYY-MM-DD`.
    pub date_key: String,
    pub apps: Vec<DailyAppUsage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PomodoroConfig {
    pub work_minutes: u16,
    pub short_break_minutes: u16,
    pub long_break_minutes: u16,
    pub cycles_before_long_break: u8,
}

impl Default for PomodoroConfig {
    fn default() -> Self {
        Self {
            work_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            cycles_before_long_break: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionHealth {
    pub usage_access: bool,
    pub display_over_apps: bool,
    pub unrestricted_battery: bool,
    pub accessibility_service: bool,
}

impl Default for PermissionHealth {
    fn default() -> Self {
        Self {
            usage_access: false,
            display_over_apps: false,
            unrestricted_battery: false,
            accessibility_service: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StillState {
    pub schema_version: u32,
    pub version_name: String,
    pub version_code: u32,
    /// Locks active focus timers only (no Device Admin, no uninstall protection).
    pub timer_strict_lock: bool,
    pub youtube_guard: YouTubeGuardConfig,
    pub short_form: HashMap<ShortFormPlatform, ShortFormRule>,
    pub app_limits: Vec<AppLimit>,
    /// User-assigned P / N / U categories keyed by package name.
    pub app_categories: HashMap<String, Category>,
    pub pomodoro: PomodoroConfig,
    /// Up to 28 days of daily usage history.
    pub history: Vec<DailyUsageSnapshot>,
    /// ISO date key of the active day for daily counter resets.
    pub active_date_key: String,
}

impl StillState {
    pub fn new(date_key: impl Into<String>) -> Self {
        let mut short_form = HashMap::new();
        short_form.insert(ShortFormPlatform::YouTubeShorts, ShortFormRule::strict());
        short_form.insert(ShortFormPlatform::InstagramReels, ShortFormRule::strict());
        short_form.insert(ShortFormPlatform::SnapchatSpotlight, ShortFormRule::strict());

        let mut app_categories = HashMap::new();
        app_categories.insert("com.google.android.youtube".to_string(), Category::Neutral);
        app_categories.insert("app.revanced.android.youtube".to_string(), Category::Neutral);
        app_categories.insert("app.rvx.android.youtube".to_string(), Category::Neutral);
        app_categories.insert("com.instagram.android".to_string(), Category::Unproductive);
        app_categories.insert("com.snapchat.android".to_string(), Category::Unproductive);
        app_categories.insert("md.obsidian".to_string(), Category::Productive);
        app_categories.insert("com.ichi2.anki".to_string(), Category::Productive);

        Self {
            schema_version: 1,
            version_name: APP_VERSION_NAME.to_string(),
            version_code: APP_VERSION_CODE,
            timer_strict_lock: false,
            youtube_guard: YouTubeGuardConfig::default(),
            short_form,
            app_limits: Vec::new(),
            app_categories,
            pomodoro: PomodoroConfig::default(),
            history: Vec::new(),
            active_date_key: date_key.into(),
        }
    }
}

/// Immutable, pre-normalized in-memory cache swapped atomically via `ArcSwap`.
/// Built once on load and rebuilt only when settings mutate — zero disk reads
/// or JSON parsing ever occur on hot accessibility events.
#[derive(Debug, Clone)]
pub struct RuleCache {
    pub auto_classify: bool,
    pub keep_study_channels_past_limit: bool,
    pub quiet_study_mode: bool,
    pub silent_nudge_only: bool,
    pub timer_strict_lock: bool,
    pub yt_whitelist: HashSet<String>,
    pub yt_blacklist: HashSet<String>,
    pub short_form_enabled: HashMap<ShortFormPlatform, bool>,
    pub short_form_limit_secs: HashMap<ShortFormPlatform, u32>,
    pub app_limits_by_pkg: HashMap<String, u32>,
    pub app_categories: HashMap<String, Category>,
}

impl RuleCache {
    pub fn from_state(state: &StillState) -> Self {
        let yt_whitelist = state
            .youtube_guard
            .whitelist
            .iter()
            .map(|s| normalize_handle(s))
            .filter(|s| !s.is_empty())
            .collect();

        let yt_blacklist = state
            .youtube_guard
            .blacklist
            .iter()
            .map(|s| normalize_handle(s))
            .filter(|s| !s.is_empty())
            .collect();

        let mut short_form_enabled = HashMap::with_capacity(3);
        let mut short_form_limit_secs = HashMap::with_capacity(3);
        for (platform, rule) in &state.short_form {
            short_form_enabled.insert(*platform, rule.enabled);
            short_form_limit_secs.insert(*platform, rule.limit_seconds());
        }

        let app_limits_by_pkg = state
            .app_limits
            .iter()
            .map(|l| (l.package_name.clone(), l.limit_seconds()))
            .collect();

        Self {
            auto_classify: state.youtube_guard.auto_classify,
            keep_study_channels_past_limit: state.youtube_guard.keep_study_channels_past_limit,
            quiet_study_mode: state.youtube_guard.quiet_study_mode,
            silent_nudge_only: state.youtube_guard.silent_nudge_only,
            timer_strict_lock: state.timer_strict_lock,
            yt_whitelist,
            yt_blacklist,
            short_form_enabled,
            short_form_limit_secs,
            app_limits_by_pkg,
            app_categories: state.app_categories.clone(),
        }
    }
}

/// Normalizes a YouTube channel name or `@handle` into a compact lookup key.
pub fn normalize_handle(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('@').trim();
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_space = false;
    for ch in trimmed.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(lower);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub fn is_youtube_package(pkg: &str) -> bool {
    YOUTUBE_PACKAGES.iter().any(|&p| p == pkg)
}

pub fn is_content_inspected_package(pkg: &str) -> bool {
    CONTENT_INSPECTED_PACKAGES.iter().any(|&p| p == pkg)
}
