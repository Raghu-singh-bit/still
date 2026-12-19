use crate::classifier::{ClassificationResult, ExtractedWatchPage, YouTubeChannelClassifier};
use crate::schema::{is_youtube_package, Category, RuleCache, ShortFormPlatform};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Intervention trigger delays mandated by Quiet Guard design.
pub const QUIET_STUDY_DELAY_MS: u64 = 550;
pub const UNPRODUCTIVE_DELAY_MS: u64 = 850;
pub const SNOOZE_DURATION_MS: u64 = 5 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "PascalCase")]
pub enum BlockerAction {
    None,
    /// Trigger YouTube Quiet Guard after `delay_ms` (550ms or 850ms).
    TriggerQuietGuard {
        channel: String,
        title: String,
        video_key: String,
        verdict: Category,
        delay_ms: u64,
        silent_nudge_only: bool,
    },
    /// Exit Shorts / Reels / Spotlight via back navigation + calm toast banner.
    ExitShortForm {
        platform: ShortFormPlatform,
        toast_message: String,
    },
    /// Show floating 80% amber warning banner (once per day per app).
    ShowAppWarning80 {
        package_name: String,
        app_label: String,
        used_minutes: u32,
        limit_minutes: u16,
    },
    /// Show full-screen OLED Still Guardrail (100% Lock).
    ShowAppLock100 {
        package_name: String,
        app_label: String,
        limit_minutes: u16,
    },
}

#[derive(Debug, Default)]
pub struct BlockerRuntime {
    /// Cached classification for the currently active video key (~0 CPU on timer ticks).
    cached_video_key: Option<String>,
    cached_result: Option<(ExtractedWatchPage, ClassificationResult)>,
    /// Active 5-minute snoozes keyed by `video_key` -> expiry epoch ms.
    snoozed_until_ms: HashMap<String, u64>,
}

impl BlockerRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invalidate_video_cache(&mut self) {
        self.cached_video_key = None;
        self.cached_result = None;
    }

    /// Snoozes a specific video key for 5 minutes ("Allow 5 minutes").
    pub fn snooze_video(&mut self, video_key: &str, now_ms: u64) {
        self.snoozed_until_ms
            .insert(video_key.to_string(), now_ms + SNOOZE_DURATION_MS);
    }

    pub fn is_snoozed(&self, video_key: &str, now_ms: u64) -> bool {
        self.snoozed_until_ms
            .get(video_key)
            .map(|&expiry| now_ms < expiry)
            .unwrap_or(false)
    }

    pub fn active_youtube_verdict(&self) -> Option<Category> {
        self.cached_result.as_ref().map(|(_, res)| res.category)
    }

    /// Evaluates a YouTube watch page. Returns `(ExtractedWatchPage, ClassificationResult, BlockerAction)`.
    /// Uses cached classification when `video_key` matches the active video so repeated playback
    /// ticks cost near-zero CPU.
    pub fn evaluate_youtube_watch_page(
        &mut self,
        cache: &RuleCache,
        legacy_channel: Option<&str>,
        legacy_title: Option<&str>,
        node_strings: &[String],
        focus_session_active: bool,
        now_ms: u64,
    ) -> Option<(ExtractedWatchPage, ClassificationResult, BlockerAction)> {
        let extracted = YouTubeChannelClassifier::extract_watch_page(
            legacy_channel,
            legacy_title,
            node_strings,
        )?;

        let result = if self.cached_video_key.as_deref() == Some(extracted.video_key.as_str()) {
            self.cached_result
                .as_ref()
                .map(|(_, r)| r.clone())
                .unwrap_or_else(|| {
                    YouTubeChannelClassifier::classify(cache, &extracted.channel, &extracted.title)
                })
        } else {
            let fresh =
                YouTubeChannelClassifier::classify(cache, &extracted.channel, &extracted.title);
            self.cached_video_key = Some(extracted.video_key.clone());
            self.cached_result = Some((extracted.clone(), fresh.clone()));
            fresh
        };

        if self.is_snoozed(&extracted.video_key, now_ms) {
            return Some((extracted, result, BlockerAction::None));
        }

        let quiet_active = cache.quiet_study_mode || focus_session_active;

        let action = match result.category {
            Category::Productive => BlockerAction::None,
            Category::Unproductive => BlockerAction::TriggerQuietGuard {
                channel: extracted.channel.clone(),
                title: extracted.title.clone(),
                video_key: extracted.video_key.clone(),
                verdict: Category::Unproductive,
                delay_ms: if quiet_active {
                    QUIET_STUDY_DELAY_MS
                } else {
                    UNPRODUCTIVE_DELAY_MS
                },
                silent_nudge_only: cache.silent_nudge_only,
            },
            Category::Neutral => {
                if quiet_active {
                    BlockerAction::TriggerQuietGuard {
                        channel: extracted.channel.clone(),
                        title: extracted.title.clone(),
                        video_key: extracted.video_key.clone(),
                        verdict: Category::Neutral,
                        delay_ms: QUIET_STUDY_DELAY_MS,
                        silent_nudge_only: cache.silent_nudge_only,
                    }
                } else {
                    BlockerAction::None
                }
            }
        };

        Some((extracted, result, action))
    }

    /// Evaluates whether a short-form feed (Shorts / Reels / Spotlight) should be exited.
    pub fn evaluate_short_form(
        cache: &RuleCache,
        platform: ShortFormPlatform,
        used_seconds_today: u32,
    ) -> BlockerAction {
        let enabled = cache
            .short_form_enabled
            .get(&platform)
            .copied()
            .unwrap_or(false);
        if !enabled {
            return BlockerAction::None;
        }

        let limit_secs = cache
            .short_form_limit_secs
            .get(&platform)
            .copied()
            .unwrap_or(0);

        if used_seconds_today >= limit_secs {
            let label = match platform {
                ShortFormPlatform::YouTubeShorts => "YouTube Shorts",
                ShortFormPlatform::InstagramReels => "Instagram Reels",
                ShortFormPlatform::SnapchatSpotlight => "Snapchat Spotlight",
            };
            let toast_message = if limit_secs == 0 {
                format!("{} paused — staying Still.", label)
            } else {
                format!("{} daily allowance reached.", label)
            };
            BlockerAction::ExitShortForm {
                platform,
                toast_message,
            }
        } else {
            BlockerAction::None
        }
    }

    /// Evaluates per-app daily limits (80% warning banner / 100% OLED guardrail),
    /// automatically exempting YouTube when the active channel is Productive and
    /// `keep_study_channels_past_limit` is enabled.
    pub fn evaluate_app_limit(
        &self,
        cache: &RuleCache,
        package_name: &str,
        app_label: &str,
        used_seconds_today: u32,
        warned_80_today: bool,
    ) -> BlockerAction {
        let Some(&limit_secs) = cache.app_limits_by_pkg.get(package_name) else {
            return BlockerAction::None;
        };
        if limit_secs == 0 {
            return BlockerAction::None;
        }

        // Exempt Productive YouTube channels when Keep Study Channels Open Past Limit is enabled.
        if is_youtube_package(package_name)
            && cache.keep_study_channels_past_limit
            && self.active_youtube_verdict() == Some(Category::Productive)
        {
            return BlockerAction::None;
        }

        let limit_minutes = (limit_secs / 60) as u16;
        if used_seconds_today >= limit_secs {
            return BlockerAction::ShowAppLock100 {
                package_name: package_name.to_string(),
                app_label: app_label.to_string(),
                limit_minutes,
            };
        }

        let threshold_80 = (limit_secs * 4) / 5;
        if !warned_80_today && used_seconds_today >= threshold_80 {
            return BlockerAction::ShowAppWarning80 {
                package_name: package_name.to_string(),
                app_label: app_label.to_string(),
                used_minutes: used_seconds_today / 60,
                limit_minutes,
            };
        }

        BlockerAction::None
    }
}
