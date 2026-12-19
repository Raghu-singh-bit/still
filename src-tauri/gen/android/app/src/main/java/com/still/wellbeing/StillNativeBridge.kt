package com.still.wellbeing

/**
 * Thin JNI bridge delegating all classification, rule evaluation,
 * analytics aggregation, and state persistence to Rust `still-core`.
 */
object StillNativeBridge {
    init {
        System.loadLibrary("still_app_lib")
    }

    external fun nativeInitEngine(statePath: String, dateKey: String)
    external fun nativeOnAccessibilityEvent(eventJson: String): String
    external fun nativeOnQuietGuardAction(actionJson: String)
    external fun nativeRecordYouTubeWatchDelta(verdictCode: Int, deltaSeconds: Int, nowMs: Long)
    external fun nativeSyncUsageSnapshot(dateKey: String, usageJson: String): Long
}
