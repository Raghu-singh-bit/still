use crate::schema::{Category, DailyUsageSnapshot, StillState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Adaptive UsageStats polling intervals (battery optimization #5).
pub const USAGE_POLL_NORMAL_MS: u64 = 45_000;
pub const USAGE_POLL_NEAR_LIMIT_MS: u64 = 15_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Timeframe {
    Today,
    Days7,
    Days28,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsageRow {
    pub package_name: String,
    pub app_label: String,
    pub seconds: u32,
    pub category: Category,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailySeriesPoint {
    pub date_key: String,
    pub productive_minutes: u32,
    pub neutral_minutes: u32,
    pub unproductive_minutes: u32,
    pub score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsSummary {
    pub timeframe: Timeframe,
    pub productivity_score: u8,
    pub total_seconds: u32,
    pub productive_seconds: u32,
    pub neutral_seconds: u32,
    pub unproductive_seconds: u32,
    pub series: Vec<DailySeriesPoint>,
    pub apps: Vec<AppUsageRow>,
}

/// Computes Daily Productivity Score (0–100%).
/// Formula: Productive = 1.0 weight, Neutral = 0.5 weight, Unproductive = 0.0 weight.
/// Returns 100 when total tracked time is 0 (clean slate).
pub fn compute_productivity_score(productive_secs: u32, neutral_secs: u32, unproductive_secs: u32) -> u8 {
    let total = productive_secs as u64 + neutral_secs as u64 + unproductive_secs as u64;
    if total == 0 {
        return 100;
    }
    let weighted = (productive_secs as u64 * 100) + (neutral_secs as u64 * 50);
    ((weighted + total / 2) / total).min(100) as u8
}

/// Computes the adaptive UsageStats polling cadence:
/// returns `15_000ms` if ANY capped app has crossed 75% of its daily limit,
/// otherwise `45_000ms` to maximize battery life.
pub fn recommended_usage_poll_interval_ms(state: &StillState) -> u64 {
    let Some(today) = state
        .history
        .iter()
        .find(|d| d.date_key == state.active_date_key)
    else {
        return USAGE_POLL_NORMAL_MS;
    };

    for limit in &state.app_limits {
        let cap_secs = limit.limit_seconds();
        if cap_secs == 0 {
            continue;
        }
        if let Some(usage) = today.apps.iter().find(|a| a.package_name == limit.package_name) {
            if usage.seconds * 4 >= cap_secs * 3 {
                return USAGE_POLL_NEAR_LIMIT_MS;
            }
        }
    }

    USAGE_POLL_NORMAL_MS
}

/// Aggregates usage across `Today`, `7d`, or `28d` timeframes.
pub fn compute_analytics(state: &StillState, timeframe: Timeframe) -> AnalyticsSummary {
    let max_days = match timeframe {
        Timeframe::Today => 1,
        Timeframe::Days7 => 7,
        Timeframe::Days28 => 28,
    };

    let slice: &[DailyUsageSnapshot] = if state.history.len() > max_days {
        &state.history[state.history.len() - max_days..]
    } else {
        &state.history[..]
    };

    let mut total_prod: u32 = 0;
    let mut total_neut: u32 = 0;
    let mut total_unprod: u32 = 0;
    let mut series = Vec::with_capacity(slice.len());
    let mut by_pkg: HashMap<String, (String, u32)> = HashMap::new();

    for day in slice {
        let mut day_p = 0u32;
        let mut day_n = 0u32;
        let mut day_u = 0u32;

        for app in &day.apps {
            let cat = state
                .app_categories
                .get(&app.package_name)
                .copied()
                .unwrap_or(Category::Neutral);
            match cat {
                Category::Productive => day_p = day_p.saturating_add(app.seconds),
                Category::Neutral => day_n = day_n.saturating_add(app.seconds),
                Category::Unproductive => day_u = day_u.saturating_add(app.seconds),
            }
            let entry = by_pkg
                .entry(app.package_name.clone())
                .or_insert_with(|| (app.app_label.clone(), 0));
            entry.1 = entry.1.saturating_add(app.seconds);
        }

        total_prod = total_prod.saturating_add(day_p);
        total_neut = total_neut.saturating_add(day_n);
        total_unprod = total_unprod.saturating_add(day_u);

        series.push(DailySeriesPoint {
            date_key: day.date_key.clone(),
            productive_minutes: day_p / 60,
            neutral_minutes: day_n / 60,
            unproductive_minutes: day_u / 60,
            score: compute_productivity_score(day_p, day_n, day_u),
        });
    }

    let mut apps: Vec<AppUsageRow> = by_pkg
        .into_iter()
        .map(|(pkg, (label, secs))| {
            let category = state
                .app_categories
                .get(&pkg)
                .copied()
                .unwrap_or(Category::Neutral);
            AppUsageRow {
                package_name: pkg,
                app_label: label,
                seconds: secs,
                category,
            }
        })
        .collect();

    apps.sort_by(|a, b| b.seconds.cmp(&a.seconds));

    let total_seconds = total_prod
        .saturating_add(total_neut)
        .saturating_add(total_unprod);

    AnalyticsSummary {
        timeframe,
        productivity_score: compute_productivity_score(total_prod, total_neut, total_unprod),
        total_seconds,
        productive_seconds: total_prod,
        neutral_seconds: total_neut,
        unproductive_seconds: total_unprod,
        series,
        apps,
    }
}
