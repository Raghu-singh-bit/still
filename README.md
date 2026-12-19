# Still `v1.0`

Minimalist OLED-black (`#09090B`) digital wellbeing application built in **Rust** (`still-core` + Tauri v2 Mobile) with a thin native Kotlin Android shell for OS-mandated hooks.

## Architecture

- **`crates/still-core/`** — Pure Rust business logic:
  - `schema.rs`: Persisted state schema (`v1.0`, `versionCode = 10`) and atomic `ArcSwap<RuleCache>`.
  - `classifier.rs`: Zero-allocation pre-normalized YouTube whitelist/blacklist lookup, educational vs. distraction keyword scoring, and YouTube Litho watch-page node text extraction.
  - `blocker.rs`: Smart YouTube Quiet Guard (`550ms` / `850ms`), Shorts/Reels/Spotlight allowance engine, per-app 80% amber banner & 100% guardrail with Productive YouTube exemption, and per-video classification caching.
  - `timer.rs`: Pomodoro (`25/5/15`, 4-cycle tracker, phase skip) and Focus Timer (`Countdown` / `Stopwatch`, task labels, Timer Strict Lock).
  - `analytics.rs`: Daily Productivity Score (`0–100%`), `Today` / `7d` / `28d` aggregation, and adaptive UsageStats polling cadence (`45s` normal, `15s` past 75% of any limit).
  - `platform.rs`: Cross-platform OS traits for Android, Linux Wayland/Hyprland, and Windows 10.
  - `uniffi_bridge.rs`: Typed JSON/FFI bridge for Kotlin & desktop hosts.
- **`src-tauri/`** — Tauri v2 Mobile shell + Android JNI exports (`src/jni_bridge.rs`) + thin Kotlin Android system hooks (`gen/android/app/src/main/java/com/still/wellbeing/`).
- **`ui/`** — Offline OLED `#09090B` HTML/CSS/JS frontend with Lato & Noto Mono typography, splash screen, 4-tab navigation, and Settings slide-over.
- **`.github/workflows/build-apk.yml`** — CI workflow targeting JDK 17, Rust stable, `aarch64-linux-android`, `armv7-linux-androideabi`, and direct unarchived APK upload (`archive: false`).

## Battery & Performance Design

1. `ArcSwap<RuleCache>` eliminates disk reads and JSON parsing on accessibility events.
2. `TYPE_WINDOW_CONTENT_CHANGED` is strictly ignored for all packages except YouTube (Official / ReVanced / RVX), Instagram, and Snapchat.
3. `accessibility_service_config.xml` sets `notificationTimeout="250"` and omits `flagRetrieveInteractiveWindows`.
4. YouTube tree inspection is throttled to `500ms`, capped at `95` strings, and cached per active video key.
5. `UsageStatsManager` runs off the main thread with adaptive `45s` / `15s` caching.
6. `ACTION_SCREEN_OFF` pauses inspection/timers and flushes RAM-buffered watch-time increments (normal flush interval `<= 30s`).

## Strict Permission Scope

Still requests **only** 4 permissions: Usage Access, Display Over Other Apps, Unrestricted Battery, and Accessibility Service. No `DeviceAdminReceiver`, no Device Admin permission, no uninstall protection, and no Settings tamper-blocking.

## Testing `still-core`

```bash
cargo test -p still-core
```
