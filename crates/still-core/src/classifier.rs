use crate::schema::{Category, RuleCache};
use serde::{Deserialize, Serialize};

/// Pre-seeded educational / study keywords (all lowercase ASCII for fast scanning).
const PRODUCTIVE_KEYWORDS: &[&str] = &[
    "physics",
    "chemistry",
    "math",
    "mathematics",
    "jee",
    "neet",
    "cbse",
    "ncert",
    "lecture",
    "lectures",
    "coding",
    "kotlin",
    "rust",
    "java",
    "linux",
    "tutorial",
    "tutorials",
    "calculus",
    "organic",
    "algorithm",
    "algorithms",
    "systems programming",
    "computer science",
    "course",
    "study",
];

/// Pre-seeded distraction keywords (all lowercase ASCII).
const UNPRODUCTIVE_KEYWORDS: &[&str] = &[
    "vlog",
    "vlogs",
    "prank",
    "pranks",
    "meme",
    "memes",
    "gaming",
    "highlights",
    "drama",
    "anime clips",
    "anime clip",
    "edit",
    "edits",
    "roast",
    "reaction",
    "gossip",
    "funny moments",
    "gameplay",
    "stream highlights",
];

/// Common YouTube UI chrome strings ignored when scanning Litho text nodes for titles.
const YT_UI_CHROME: &[&str] = &[
    "subscribe",
    "subscribed",
    "share",
    "remix",
    "download",
    "clip",
    "save",
    "thanks",
    "comments",
    "comment",
    "description",
    "live chat",
    "up next",
    "autoplay",
    "shorts",
    "home",
    "subscriptions",
    "you",
    "library",
    "search",
    "notifications",
    "cast",
    "more actions",
    "like this video",
    "dislike this video",
    "close",
    "minimize",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedWatchPage {
    pub channel: String,
    pub title: String,
    /// Stable deduplication key for per-video classification caching & 5-minute snooze.
    pub video_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassificationResult {
    pub category: Category,
    pub reason: ClassificationReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ClassificationReason {
    Whitelisted,
    Blacklisted,
    KeywordProductive,
    KeywordUnproductive,
    AutoClassifyDisabled,
    NeutralDefault,
}

/// Zero-allocation (for normalized lookups & ASCII keyword checks) on-device classifier.
pub struct YouTubeChannelClassifier;

impl YouTubeChannelClassifier {
    /// Classifies a YouTube channel + video title against the atomic `RuleCache`.
    /// Uses stack-allocated lowercase buffers where possible to avoid heap churn on hot paths.
    pub fn classify(cache: &RuleCache, channel: &str, title: &str) -> ClassificationResult {
        let mut norm_buf = [0u8; 128];
        let norm_channel = normalize_into_stack(channel, &mut norm_buf);

        // 1. User Whitelist always takes highest precedence (zero allocation on <= 128 bytes).
        if !norm_channel.is_empty() && cache.yt_whitelist.contains(norm_channel) {
            return ClassificationResult {
                category: Category::Productive,
                reason: ClassificationReason::Whitelisted,
            };
        }

        // 2. User Blacklist takes second precedence.
        if !norm_channel.is_empty() && cache.yt_blacklist.contains(norm_channel) {
            return ClassificationResult {
                category: Category::Unproductive,
                reason: ClassificationReason::Blacklisted,
            };
        }

        if !cache.auto_classify {
            return ClassificationResult {
                category: Category::Neutral,
                reason: ClassificationReason::AutoClassifyDisabled,
            };
        }

        // 3. Fast keyword scoring across both channel name and video title.
        let mut prod_score: i32 = 0;
        let mut unprod_score: i32 = 0;

        for &kw in PRODUCTIVE_KEYWORDS {
            if contains_ascii_word_ignore_case(title, kw) {
                prod_score += 2;
            }
            if contains_ascii_word_ignore_case(channel, kw) {
                prod_score += 3;
            }
        }

        for &kw in UNPRODUCTIVE_KEYWORDS {
            if contains_ascii_word_ignore_case(title, kw) {
                unprod_score += 2;
            }
            if contains_ascii_word_ignore_case(channel, kw) {
                unprod_score += 3;
            }
        }

        if prod_score > unprod_score && prod_score >= 2 {
            ClassificationResult {
                category: Category::Productive,
                reason: ClassificationReason::KeywordProductive,
            }
        } else if unprod_score > prod_score && unprod_score >= 2 {
            ClassificationResult {
                category: Category::Unproductive,
                reason: ClassificationReason::KeywordUnproductive,
            }
        } else {
            ClassificationResult {
                category: Category::Neutral,
                reason: ClassificationReason::NeutralDefault,
            }
        }
    }

    /// Extracts channel & title from bounded AccessibilityNodeInfo strings (max ~95 strings)
    /// supporting both legacy YouTube view IDs and modern Litho watch-page layouts:
    /// legacy view IDs -> "Go to channel ..." -> "Subscribe to ..." -> "@handle" -> non-chrome title text.
    pub fn extract_watch_page(
        legacy_channel: Option<&str>,
        legacy_title: Option<&str>,
        node_strings: &[String],
    ) -> Option<ExtractedWatchPage> {
        // Channel resolution priority chain
        let mut channel = legacy_channel
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        if channel.is_none() {
            for s in node_strings {
                let t = s.trim();
                if let Some(rest) = strip_prefix_ignore_ascii_case(t, "go to channel ") {
                    let cleaned = rest.trim_end_matches('.').trim();
                    if !cleaned.is_empty() {
                        channel = Some(cleaned.to_string());
                        break;
                    }
                }
            }
        }

        if channel.is_none() {
            for s in node_strings {
                let t = s.trim();
                if let Some(rest) = strip_prefix_ignore_ascii_case(t, "subscribe to ") {
                    let cleaned = rest
                        .trim_end_matches('.')
                        .trim_end_matches(" channel")
                        .trim();
                    if !cleaned.is_empty() {
                        channel = Some(cleaned.to_string());
                        break;
                    }
                }
            }
        }

        if channel.is_none() {
            for s in node_strings {
                if let Some(handle) = extract_at_handle(s) {
                    channel = Some(handle.to_string());
                    break;
                }
            }
        }

        // Title resolution: legacy view ID first, then first substantive non-chrome string.
        let mut title = legacy_title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        if title.is_none() {
            let chan_ref = channel.as_deref().unwrap_or("");
            for s in node_strings {
                let t = s.trim();
                if t.len() < 8 || t.len() > 220 {
                    continue;
                }
                if t.eq_ignore_ascii_case(chan_ref) {
                    continue;
                }
                if is_ui_chrome_or_timestamp(t) {
                    continue;
                }
                if strip_prefix_ignore_ascii_case(t, "go to channel ").is_some()
                    || strip_prefix_ignore_ascii_case(t, "subscribe to ").is_some()
                {
                    continue;
                }
                title = Some(t.to_string());
                break;
            }
        }

        let final_channel = channel.unwrap_or_default();
        let final_title = title.unwrap_or_default();

        if final_channel.is_empty() && final_title.is_empty() {
            return None;
        }

        let mut ch_buf = [0u8; 128];
        let norm_ch = normalize_into_stack(&final_channel, &mut ch_buf);
        let mut ti_buf = [0u8; 128];
        let norm_ti = normalize_into_stack(&final_title, &mut ti_buf);
        let video_key = format!("{}::{}", norm_ch, norm_ti);

        Some(ExtractedWatchPage {
            channel: if final_channel.is_empty() {
                "Unknown Channel".to_string()
            } else {
                final_channel
            },
            title: final_title,
            video_key,
        })
    }
}

/// Normalizes a channel/handle into a fixed stack buffer (zero heap allocation).
fn normalize_into_stack<'a>(raw: &str, buf: &'a mut [u8; 128]) -> &'a str {
    let trimmed = raw.trim().trim_start_matches('@').trim();
    let mut len = 0usize;
    let mut prev_space = false;

    for b in trimmed.bytes() {
        if len >= buf.len() {
            break;
        }
        if b.is_ascii_whitespace() {
            if !prev_space && len > 0 {
                buf[len] = b' ';
                len += 1;
                prev_space = true;
            }
        } else if b.is_ascii() {
            buf[len] = b.to_ascii_lowercase();
            len += 1;
            prev_space = false;
        }
    }

    if len > 0 && buf[len - 1] == b' ' {
        len -= 1;
    }

    std::str::from_utf8(&buf[..len]).unwrap_or("")
}

/// Case-insensitive whole-word / phrase match without allocating lowercase strings.
fn contains_ascii_word_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return false;
    }

    for start in 0..=(h.len() - n.len()) {
        let mut matched = true;
        for i in 0..n.len() {
            if h[start + i].to_ascii_lowercase() != n[i] {
                matched = false;
                break;
            }
        }
        if matched {
            let left_ok = start == 0 || !h[start - 1].is_ascii_alphanumeric();
            let end = start + n.len();
            let right_ok = end == h.len() || !h[end].is_ascii_alphanumeric();
            if left_ok && right_ok {
                return true;
            }
        }
    }
    false
}

fn strip_prefix_ignore_ascii_case<'a>(s: &'a str, prefix_lower: &str) -> Option<&'a str> {
    if s.len() < prefix_lower.len() {
        return None;
    }
    let head = s.get(..prefix_lower.len())?;
    if head.eq_ignore_ascii_case(prefix_lower) {
        s.get(prefix_lower.len()..)
    } else {
        None
    }
}

/// Extracts `@handle` tokens (3..=30 chars of `[A-Za-z0-9_.-]`) without regex overhead.
pub fn extract_at_handle(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            let mut end = i + 1;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric()
                    || matches!(bytes[end], b'_' | b'.' | b'-'))
            {
                end += 1;
            }
            let handle_len = end - (start + 1);
            if (3..=30).contains(&handle_len) {
                return text.get(start..end);
            }
            i = end;
        } else {
            i += 1;
        }
    }
    None
}

fn is_ui_chrome_or_timestamp(s: &str) -> bool {
    let lower = s.trim();
    if YT_UI_CHROME.iter().any(|&c| lower.eq_ignore_ascii_case(c)) {
        return true;
    }
    // Filter pure timestamps like "12:34" or "1:02:15" and view counters like "1.2M views"
    if lower
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b':' | b'/' | b' '))
    {
        return true;
    }
    let low = lower.to_ascii_lowercase();
    if low.ends_with(" views") || low.ends_with(" subscribers") || low.ends_with(" ago") {
        return true;
    }
    false
}
