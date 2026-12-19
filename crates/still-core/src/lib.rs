pub mod analytics;
pub mod blocker;
pub mod classifier;
pub mod platform;
pub mod schema;
pub mod timer;
pub mod uniffi_bridge;

use analytics::{compute_analytics, recommended_usage_poll_interval_ms, AnalyticsSummary, Timeframe};
use arc_swap::ArcSwap;
use blocker::{BlockerAction, BlockerRuntime};
use parking_lot::{Mutex, RwLock};
use schema::{
    is_youtube_package, normalize_handle, AppLimit, Category, DailyAppUsage, DailyUsageSnapshot,
    PomodoroConfig, RuleCache, ShortFormPlatform, StillState,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use timer::{FocusLabel, TimerEngine, TimerSnapshot};

/// Flush RAM-buffered watch-time increments to disk at most every 30 seconds.
pub const WRITE_BATCH_INTERVAL_MS: u64 = 30_000;

/// Central thread-safe Rust engine for Still.
///
/// Performance invariants:
/// - `rule_cache`: lock-free `ArcSwap<RuleCache>` read on every accessibility event (zero JSON/disk I/O).
/// - `dirty_watch_buffer`: watch-time increments buffered in RAM and flushed at most every 30s,
///   on app switch, or on `ACTION_SCREEN_OFF`.
pub struct StillEngine {
    state_path: PathBuf,
    state: RwLock<StillState>,
    rule_cache: ArcSwap<RuleCache>,
    blocker: Mutex<BlockerRuntime>,
    timer: Mutex<TimerEngine>,
    screen_off: AtomicBool,
    last_flush_ms: Mutex<u64>,
    dirty_watch_buffer: AtomicBool,
    active_package: Mutex<Option<String>>,
}

impl StillEngine {
    /// Loads persisted JSON state from `state_path` once and builds the initial `RuleCache`.
    pub fn open(state_path: impl AsRef<Path>, today_date_key: &str) -> Self {
        let path = state_path.as_ref().to_path_buf();
        let mut loaded = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StillState>(&raw).ok())
            .unwrap_or_else(|| StillState::new(today_date_key));

        if loaded.active_date_key != today_date_key {
            Self::rollover_day(&mut loaded, today_date_key);
        }

        let cache = Arc::new(RuleCache::from_state(&loaded));
        let pomodoro_cfg = loaded.pomodoro.clone();

        Self {
            state_path: path,
            state: RwLock::new(loaded),
            rule_cache: ArcSwap::new(cache),
            blocker: Mutex::new(BlockerRuntime::new()),
            timer: Mutex::new(TimerEngine::new(pomodoro_cfg)),
            screen_off: AtomicBool::new(false),
            last_flush_ms: Mutex::new(0),
            dirty_watch_buffer: AtomicBool::new(false),
            active_package: Mutex::new(None),
        }
    }

    fn rollover_day(state: &mut StillState, new_date_key: &str) {
        state.active_date_key = new_date_key.to_string();
        state.youtube_guard.study_yt_seconds_today = 0;
        state.youtube_guard.distracting_yt_seconds_today = 0;
        for rule in state.short_form.values_mut() {
            rule.used_seconds_today = 0;
        }
        for limit in &mut state.app_limits {
            limit.warned_80_today = false;
        }
    }

    /// Rebuilds the lock-free `RuleCache` and persists state immediately when user settings change.
    fn rebuild_cache_and_persist(&self) {
        let guard = self.state.read();
        self.rule_cache.store(Arc::new(RuleCache::from_state(&guard)));
        let _ = self.persist_locked(&guard);
    }

    fn persist_locked(&self, state: &StillState) -> std::io::Result<()> {
        if let Some(parent) = self.state_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.state_path.with_extension("json.tmp");
        let payload = serde_json::to_vec(state)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&tmp, payload)?;
        fs::rename(tmp, &self.state_path)?;
        self.dirty_watch_buffer.store(false, Ordering::Release);
        Ok(())
    }

    /// Flushes RAM-buffered watch-time increments if dirty and either `force` is true
    /// (app switch / screen off) or `>= 30s` elapsed since the last write.
    pub fn maybe_flush(&self, now_ms: u64, force: bool) {
        if !self.dirty_watch_buffer.load(Ordering::Acquire) {
            return;
        }
        let mut last = self.last_flush_ms.lock();
        if force || now_ms.saturating_sub(*last) >= WRITE_BATCH_INTERVAL_MS {
            let guard = self.state.read();
            if self.persist_locked(&guard).is_ok() {
                *last = now_ms;
            }
        }
    }

    pub fn snapshot_state(&self) -> StillState {
        self.state.read().clone()
    }

    pub fn rule_cache(&self) -> Arc<RuleCache> {
        self.rule_cache.load_full()
    }

    // -------------------------------------------------------------------------
    // Hot Accessibility / OS Event Handlers (zero disk I/O)
    // -------------------------------------------------------------------------

    pub fn on_screen_off(&self, now_ms: u64) {
        self.screen_off.store(true, Ordering::Release);
        self.blocker.lock().invalidate_video_cache();
        self.maybe_flush(now_ms, true);
    }

    pub fn on_screen_on(&self) {
        self.screen_off.store(false, Ordering::Release);
    }

    pub fn is_screen_off(&self) -> bool {
        self.screen_off.load(Ordering::Acquire)
    }

    pub fn on_foreground_changed(
        &self,
        package_name: &str,
        app_label: &str,
        now_ms: u64,
    ) -> BlockerAction {
        if self.is_screen_off() {
            return BlockerAction::None;
        }

        let switched = {
            let mut active = self.active_package.lock();
            let changed = active.as_deref() != Some(package_name);
            if changed {
                *active = Some(package_name.to_string());
            }
            changed
        };

        if switched {
            if !is_youtube_package(package_name) {
                self.blocker.lock().invalidate_video_cache();
            }
            // Flush RAM watch-time buffer cleanly on app switch.
            self.maybe_flush(now_ms, true);
        }

        let cache = self.rule_cache.load();
        let (used_secs, warned_80) = {
            let st = self.state.read();
            let used = st
                .history
                .iter()
                .find(|d| d.date_key == st.active_date_key)
                .and_then(|d| d.apps.iter().find(|a| a.package_name == package_name))
                .map(|a| a.seconds)
                .unwrap_or(0);
            let warned = st
                .app_limits
                .iter()
                .find(|l| l.package_name == package_name)
                .map(|l| l.warned_80_today)
                .unwrap_or(false);
            (used, warned)
        };

        let action = self.blocker.lock().evaluate_app_limit(
            &cache,
            package_name,
            app_label,
            used_secs,
            warned_80,
        );

        if matches!(action, BlockerAction::ShowAppWarning80 { .. }) {
            let mut st = self.state.write();
            if let Some(lim) = st.app_limits.iter_mut().find(|l| l.package_name == package_name) {
                lim.warned_80_today = true;
                self.dirty_watch_buffer.store(true, Ordering::Release);
            }
        }

        action
    }

    pub fn on_youtube_watch_page(
        &self,
        package_name: &str,
        legacy_channel: Option<&str>,
        legacy_title: Option<&str>,
        node_strings: &[String],
        now_ms: u64,
    ) -> BlockerAction {
        if self.is_screen_off() || !is_youtube_package(package_name) {
            return BlockerAction::None;
        }

        let cache = self.rule_cache.load();
        let focus_active = self.timer.lock().is_focus_session_active();
        let eval = self.blocker.lock().evaluate_youtube_watch_page(
            &cache,
            legacy_channel,
            legacy_title,
            node_strings,
            focus_active,
            now_ms,
        );

        let Some((extracted, result, action)) = eval else {
            return BlockerAction::None;
        };

        // Update live Blockers tab readout in RAM (no disk write).
        {
            let mut st = self.state.write();
            st.youtube_guard.last_detected_channel = Some(extracted.channel);
            st.youtube_guard.last_detected_title = Some(extracted.title);
            st.youtube_guard.last_detected_verdict = Some(result.category);
        }

        action
    }

    /// Buffers YouTube watch-time increments in RAM and flushes at most every 30 seconds.
    pub fn record_youtube_watch_delta(&self, verdict: Category, delta_seconds: u32, now_ms: u64) {
        if self.is_screen_off() || delta_seconds == 0 {
            return;
        }
        {
            let mut st = self.state.write();
            match verdict {
                Category::Productive => {
                    st.youtube_guard.study_yt_seconds_today = st
                        .youtube_guard
                        .study_yt_seconds_today
                        .saturating_add(delta_seconds);
                }
                Category::Unproductive => {
                    st.youtube_guard.distracting_yt_seconds_today = st
                        .youtube_guard
                        .distracting_yt_seconds_today
                        .saturating_add(delta_seconds);
                }
                Category::Neutral => {}
            }
        }
        self.dirty_watch_buffer.store(true, Ordering::Release);
        self.maybe_flush(now_ms, false);
    }

    pub fn on_short_form_tick(
        &self,
        platform: ShortFormPlatform,
        delta_seconds: u32,
        now_ms: u64,
    ) -> BlockerAction {
        if self.is_screen_off() {
            return BlockerAction::None;
        }

        let used_secs = {
            let mut st = self.state.write();
            let rule = st
                .short_form
                .entry(platform)
                .or_insert_with(schema::ShortFormRule::strict);
            rule.used_seconds_today = rule.used_seconds_today.saturating_add(delta_seconds);
            rule.used_seconds_today
        };

        if delta_seconds > 0 {
            self.dirty_watch_buffer.store(true, Ordering::Release);
            self.maybe_flush(now_ms, false);
        }

        let cache = self.rule_cache.load();
        BlockerRuntime::evaluate_short_form(&cache, platform, used_secs)
    }

    pub fn invalidate_youtube_cache(&self) {
        self.blocker.lock().invalidate_video_cache();
    }

    pub fn snooze_youtube_video(&self, video_key: &str, now_ms: u64) {
        self.blocker.lock().snooze_video(video_key, now_ms);
    }

    // -------------------------------------------------------------------------
    // Settings & Configuration Mutations (rebuild ArcSwap RuleCache)
    // -------------------------------------------------------------------------

    pub fn set_youtube_flags(
        &self,
        auto_classify: bool,
        keep_study_past_limit: bool,
        quiet_study_mode: bool,
        silent_nudge_only: bool,
    ) {
        {
            let mut st = self.state.write();
            st.youtube_guard.auto_classify = auto_classify;
            st.youtube_guard.keep_study_channels_past_limit = keep_study_past_limit;
            st.youtube_guard.quiet_study_mode = quiet_study_mode;
            st.youtube_guard.silent_nudge_only = silent_nudge_only;
        }
        self.blocker.lock().invalidate_video_cache();
        self.rebuild_cache_and_persist();
    }

    pub fn add_youtube_whitelist(&self, channel: &str) {
        let norm = normalize_handle(channel);
        if norm.is_empty() {
            return;
        }
        {
            let mut st = self.state.write();
            st.youtube_guard.blacklist.retain(|c| c != &norm);
            if !st.youtube_guard.whitelist.contains(&norm) {
                st.youtube_guard.whitelist.push(norm);
            }
        }
        self.blocker.lock().invalidate_video_cache();
        self.rebuild_cache_and_persist();
    }

    pub fn remove_youtube_whitelist(&self, channel: &str) {
        let norm = normalize_handle(channel);
        {
            let mut st = self.state.write();
            st.youtube_guard.whitelist.retain(|c| c != &norm);
        }
        self.blocker.lock().invalidate_video_cache();
        self.rebuild_cache_and_persist();
    }

    pub fn set_short_form_rule(&self, platform: ShortFormPlatform, enabled: bool, limit_minutes: u16) {
        let clamped = limit_minutes.min(30);
        {
            let mut st = self.state.write();
            let entry = st
                .short_form
                .entry(platform)
                .or_insert_with(schema::ShortFormRule::strict);
            entry.enabled = enabled;
            entry.daily_limit_minutes = clamped;
        }
        self.rebuild_cache_and_persist();
    }

    pub fn upsert_app_limit(&self, package_name: &str, app_label: &str, daily_limit_minutes: u16) {
        {
            let mut st = self.state.write();
            if let Some(existing) = st.app_limits.iter_mut().find(|l| l.package_name == package_name) {
                existing.app_label = app_label.to_string();
                existing.daily_limit_minutes = daily_limit_minutes;
            } else {
                st.app_limits.push(AppLimit {
                    package_name: package_name.to_string(),
                    app_label: app_label.to_string(),
                    daily_limit_minutes,
                    warned_80_today: false,
                });
            }
        }
        self.rebuild_cache_and_persist();
    }

    pub fn remove_app_limit(&self, package_name: &str) {
        {
            let mut st = self.state.write();
            st.app_limits.retain(|l| l.package_name != package_name);
        }
        self.rebuild_cache_and_persist();
    }

    pub fn set_app_category(&self, package_name: &str, category: Category) {
        {
            let mut st = self.state.write();
            st.app_categories.insert(package_name.to_string(), category);
        }
        self.rebuild_cache_and_persist();
    }

    pub fn set_timer_strict_lock(&self, enabled: bool) {
        {
            let mut st = self.state.write();
            st.timer_strict_lock = enabled;
        }
        self.rebuild_cache_and_persist();
    }

    pub fn update_today_usage(&self, date_key: &str, apps: Vec<DailyAppUsage>) -> u64 {
        let poll_ms = {
            let mut st = self.state.write();
            if st.active_date_key != date_key {
                Self::rollover_day(&mut st, date_key);
            }
            if let Some(day) = st.history.iter_mut().find(|d| d.date_key == date_key) {
                day.apps = apps;
            } else {
                st.history.push(DailyUsageSnapshot {
                    date_key: date_key.to_string(),
                    apps,
                });
                if st.history.len() > 28 {
                    let excess = st.history.len() - 28;
                    st.history.drain(0..excess);
                }
            }
            recommended_usage_poll_interval_ms(&st)
        };
        self.dirty_watch_buffer.store(true, Ordering::Release);
        poll_ms
    }

    pub fn analytics(&self, timeframe: Timeframe) -> AnalyticsSummary {
        let st = self.state.read();
        compute_analytics(&st, timeframe)
    }

    // -------------------------------------------------------------------------
    // Timer Controls
    // -------------------------------------------------------------------------

    pub fn update_pomodoro_config(&self, config: PomodoroConfig) {
        {
            let mut st = self.state.write();
            st.pomodoro = config.clone();
        }
        self.timer.lock().update_pomodoro_config(config);
        self.rebuild_cache_and_persist();
    }

    pub fn start_pomodoro(&self, label: FocusLabel) -> TimerSnapshot {
        let strict = self.rule_cache.load().timer_strict_lock;
        let mut t = self.timer.lock();
        t.start_pomodoro(label);
        t.snapshot(strict)
    }

    pub fn start_focus_countdown(&self, minutes: u16, label: FocusLabel) -> TimerSnapshot {
        let strict = self.rule_cache.load().timer_strict_lock;
        let mut t = self.timer.lock();
        t.start_focus_countdown(minutes, label);
        t.snapshot(strict)
    }

    pub fn start_focus_stopwatch(&self, label: FocusLabel) -> TimerSnapshot {
        let strict = self.rule_cache.load().timer_strict_lock;
        let mut t = self.timer.lock();
        t.start_focus_stopwatch(label);
        t.snapshot(strict)
    }

    pub fn tick_timer(&self, delta_secs: u32) -> (bool, TimerSnapshot) {
        let strict = self.rule_cache.load().timer_strict_lock;
        let mut t = self.timer.lock();
        let completed = if self.is_screen_off() {
            false
        } else {
            t.tick(delta_secs)
        };
        (completed, t.snapshot(strict))
    }

    pub fn skip_timer_phase(&self) -> TimerSnapshot {
        let strict = self.rule_cache.load().timer_strict_lock;
        let mut t = self.timer.lock();
        t.skip_phase();
        t.snapshot(strict)
    }

    pub fn end_timer_session(&self, held_ms: u64) -> Result<TimerSnapshot, &'static str> {
        let strict = self.rule_cache.load().timer_strict_lock;
        let mut t = self.timer.lock();
        t.try_end_session(strict, held_ms)?;
        Ok(t.snapshot(strict))
    }

    pub fn timer_snapshot(&self) -> TimerSnapshot {
        let strict = self.rule_cache.load().timer_strict_lock;
        self.timer.lock().snapshot(strict)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::{
        compute_productivity_score, USAGE_POLL_NEAR_LIMIT_MS, USAGE_POLL_NORMAL_MS,
    };
    use crate::blocker::{QUIET_STUDY_DELAY_MS, UNPRODUCTIVE_DELAY_MS};
    use crate::classifier::{ClassificationReason, YouTubeChannelClassifier};
    use crate::timer::{PomodoroPhase, TimerStatus};
    use tempfile::tempdir;

    #[test]
    fn classifier_respects_whitelist_blacklist_and_keywords() {
        let mut state = StillState::new("2026-12-19");
        state.youtube_guard.whitelist.push("@PhysicsWallah".into());
        state.youtube_guard.blacklist.push("DailyVlogs".into());
        let cache = RuleCache::from_state(&state);

        // Whitelist overrides even distraction keywords in title.
        let r1 = YouTubeChannelClassifier::classify(&cache, "@physicswallah", "Funny Vlog");
        assert_eq!(r1.category, Category::Productive);
        assert_eq!(r1.reason, ClassificationReason::Whitelisted);

        // Blacklist overrides educational keywords.
        let r2 = YouTubeChannelClassifier::classify(&cache, "DailyVlogs", "Rust Tutorial");
        assert_eq!(r2.category, Category::Unproductive);
        assert_eq!(r2.reason, ClassificationReason::Blacklisted);

        // Pre-seeded educational keyword scoring.
        let r3 = YouTubeChannelClassifier::classify(
            &cache,
            "UnknownTeacher",
            "JEE Physics Rotational Motion NCERT Lecture",
        );
        assert_eq!(r3.category, Category::Productive);

        // Pre-seeded distraction keyword scoring.
        let r4 = YouTubeChannelClassifier::classify(
            &cache,
            "RandomClipper",
            "Best Gaming Highlights & Anime Clips Edits",
        );
        assert_eq!(r4.category, Category::Unproductive);
    }

    #[test]
    fn litho_extraction_priority_chain_works() {
        let nodes = vec![
            "Subscribe".to_string(),
            "12:45".to_string(),
            "Go to channel Jon Gjengset".to_string(),
            "Crust of Rust: Lifetime Annotations Explained".to_string(),
            "Share".to_string(),
        ];
        let page = YouTubeChannelClassifier::extract_watch_page(None, None, &nodes).unwrap();
        assert_eq!(page.channel, "Jon Gjengset");
        assert_eq!(page.title, "Crust of Rust: Lifetime Annotations Explained");

        // Fallback to @handle extraction.
        let handle_nodes = vec![
            "1.4M views".to_string(),
            "Watch @3blue1brown".to_string(),
            "Linear Algebra Essence of Calculus".to_string(),
        ];
        let page2 = YouTubeChannelClassifier::extract_watch_page(None, None, &handle_nodes).unwrap();
        assert_eq!(page2.channel, "@3blue1brown");
    }

    #[test]
    fn quiet_guard_delays_snooze_and_productive_yt_exemption() {
        let dir = tempdir().unwrap();
        let engine = StillEngine::open(dir.path().join("still.json"), "2026-12-19");

        // 1. Unproductive video triggers 850ms delay normally.
        let nodes = vec![
            "Go to channel PrankBros".to_string(),
            "Insane Mall Pranks & Vlogs".to_string(),
        ];
        let action = engine.on_youtube_watch_page(
            "app.revanced.android.youtube",
            None,
            None,
            &nodes,
            1_000,
        );
        match action {
            BlockerAction::TriggerQuietGuard {
                delay_ms,
                verdict,
                video_key,
                ..
            } => {
                assert_eq!(delay_ms, UNPRODUCTIVE_DELAY_MS);
                assert_eq!(verdict, Category::Unproductive);

                // Snooze for 5 minutes -> suppressed.
                engine.snooze_youtube_video(&video_key, 2_000);
                let snoozed = engine.on_youtube_watch_page(
                    "app.revanced.android.youtube",
                    None,
                    None,
                    &nodes,
                    10_000,
                );
                assert_eq!(snoozed, BlockerAction::None);
            }
            other => panic!("Expected TriggerQuietGuard, got {:?}", other),
        }

        // 2. Quiet Study Mode pauses Neutral videos after 550ms.
        engine.set_youtube_flags(true, true, true, false);
        let neutral_nodes = vec![
            "Go to channel DocumentaryHouse".to_string(),
            "History of Ancient Architecture".to_string(),
        ];
        let action2 = engine.on_youtube_watch_page(
            "com.google.android.youtube",
            None,
            None,
            &neutral_nodes,
            20_000,
        );
        assert!(matches!(
            action2,
            BlockerAction::TriggerQuietGuard {
                delay_ms: QUIET_STUDY_DELAY_MS,
                verdict: Category::Neutral,
                ..
            }
        ));

        // 3. Productive YT channel is exempt from YouTube's daily app limit.
        engine.upsert_app_limit("com.google.android.youtube", "YouTube", 30);
        engine.update_today_usage(
            "2026-12-19",
            vec![DailyAppUsage {
                package_name: "com.google.android.youtube".into(),
                app_label: "YouTube".into(),
                seconds: 2_400, // 40m > 30m limit
            }],
        );
        let study_nodes = vec![
            "Go to channel 3blue1brown".to_string(),
            "Fourier Transform Math Lecture".to_string(),
        ];
        assert_eq!(
            engine.on_youtube_watch_page("com.google.android.youtube", None, None, &study_nodes, 30_000),
            BlockerAction::None
        );
        assert_eq!(
            engine.on_foreground_changed("com.google.android.youtube", "YouTube", 31_000),
            BlockerAction::None
        );
    }

    #[test]
    fn adaptive_polling_tightens_past_75_percent() {
        let dir = tempdir().unwrap();
        let engine = StillEngine::open(dir.path().join("still.json"), "2026-12-19");
        engine.upsert_app_limit("com.instagram.android", "Instagram", 60);

        let poll_low = engine.update_today_usage(
            "2026-12-19",
            vec![DailyAppUsage {
                package_name: "com.instagram.android".into(),
                app_label: "Instagram".into(),
                seconds: 20 * 60, // 33%
            }],
        );
        assert_eq!(poll_low, USAGE_POLL_NORMAL_MS);

        let poll_high = engine.update_today_usage(
            "2026-12-19",
            vec![DailyAppUsage {
                package_name: "com.instagram.android".into(),
                app_label: "Instagram".into(),
                seconds: 46 * 60, // 76.6%
            }],
        );
        assert_eq!(poll_high, USAGE_POLL_NEAR_LIMIT_MS);
    }

    #[test]
    fn pomodoro_cycles_strict_lock_and_hold_3s() {
        let dir = tempdir().unwrap();
        let engine = StillEngine::open(dir.path().join("still.json"), "2026-12-19");

        engine.start_pomodoro(FocusLabel::Coding);
        assert!(engine.end_timer_session(1_500).is_err());

        // Enable Timer Strict Lock -> blocks ending even with >= 3000ms hold.
        engine.set_timer_strict_lock(true);
        assert!(engine.end_timer_session(4_000).is_err());

        // Skip through 4 work cycles to reach LongBreak.
        let s1 = engine.skip_timer_phase(); // Work 1 -> ShortBreak 1
        assert_eq!(s1.phase, PomodoroPhase::ShortBreak);
        let s2 = engine.skip_timer_phase(); // ShortBreak 1 -> Work 2
        assert_eq!(s2.cycle, 2);

        engine.set_timer_strict_lock(false);
        let ended = engine.end_timer_session(3_000).unwrap();
        assert_eq!(ended.status, TimerStatus::Idle);
    }

    #[test]
    fn productivity_score_weighting() {
        assert_eq!(compute_productivity_score(0, 0, 0), 100);
        assert_eq!(compute_productivity_score(60, 0, 0), 100);
        assert_eq!(compute_productivity_score(0, 0, 60), 0);
        assert_eq!(compute_productivity_score(30, 30, 0), 75);
    }
}
