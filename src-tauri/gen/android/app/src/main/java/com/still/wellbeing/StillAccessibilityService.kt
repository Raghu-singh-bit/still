package com.still.wellbeing

import android.accessibilityservice.AccessibilityService
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Rect
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.TypedValue
import android.view.KeyEvent
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Thin Android AccessibilityService hook for Still.
 *
 * Battery & Performance guarantees:
 * 1. Ignores TYPE_WINDOW_CONTENT_CHANGED completely for every app except YouTube, Instagram, Snapchat.
 * 2. Throttles YouTube content inspection to 500ms.
 * 3. Caps node text extraction to 95 strings.
 * 4. Pauses all timers & inspection on ACTION_SCREEN_OFF and notifies Rust to flush RAM buffers.
 * 5. Zero business logic or disk/JSON rule parsing in Kotlin — all decisions live in Rust `still-core`.
 */
class StillAccessibilityService : AccessibilityService() {

    companion object {
        private val YOUTUBE_PACKAGES = setOf(
            "com.google.android.youtube",
            "app.revanced.android.youtube",
            "app.rvx.android.youtube",
        )
        private val CONTENT_INSPECTED_PACKAGES = YOUTUBE_PACKAGES + setOf(
            "com.instagram.android",
            "com.snapchat.android",
        )

        private const val YT_INSPECT_THROTTLE_MS = 500L
        private const val MAX_EXTRACTED_STRINGS = 95
        private const val PLAYER_MIN_HEIGHT_DP = 140f

        @Volatile
        var activeInstance: StillAccessibilityService? = null
            private set
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private var lastYtInspectMs = 0L
    private var lastShortFormTickMs = 0L
    private var pendingIntervention: Runnable? = null
    private var isScreenOff = false
    private lateinit var usageHelper: UsageStatsHelper

    private val screenReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val now = System.currentTimeMillis()
            when (intent?.action) {
                Intent.ACTION_SCREEN_OFF -> {
                    isScreenOff = true
                    cancelPendingIntervention()
                    usageHelper.pause()
                    val payload = JSONObject()
                        .put("type", "ScreenOff")
                        .put("now_ms", now)
                        .toString()
                    StillNativeBridge.nativeOnAccessibilityEvent(payload)
                }
                Intent.ACTION_SCREEN_ON -> {
                    isScreenOff = false
                    usageHelper.resume()
                    val payload = JSONObject()
                        .put("type", "ScreenOn")
                        .put("now_ms", now)
                        .toString()
                    StillNativeBridge.nativeOnAccessibilityEvent(payload)
                }
            }
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        activeInstance = this

        val stateFile = File(filesDir, "still_state.json").absolutePath
        val dateKey = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
        StillNativeBridge.nativeInitEngine(stateFile, dateKey)

        usageHelper = UsageStatsHelper(applicationContext)
        usageHelper.start()

        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(screenReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("UnspecifiedRegisterReceiverFlag")
            registerReceiver(screenReceiver, filter)
        }
    }

    override fun onDestroy() {
        activeInstance = null
        cancelPendingIntervention()
        runCatching { unregisterReceiver(screenReceiver) }
        if (::usageHelper.isInitialized) usageHelper.stop()
        super.onDestroy()
    }

    override fun onInterrupt() {
        cancelPendingIntervention()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null || isScreenOff) return
        val pkg = event.packageName?.toString() ?: return
        if (pkg == packageName) return

        val now = System.currentTimeMillis()

        when (event.eventType) {
            AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED -> {
                cancelPendingIntervention()
                val label = resolveAppLabel(pkg)
                val payload = JSONObject()
                    .put("type", "ForegroundChanged")
                    .put("package_name", pkg)
                    .put("app_label", label)
                    .put("now_ms", now)
                    .toString()
                dispatchRustAction(StillNativeBridge.nativeOnAccessibilityEvent(payload))
            }

            AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED -> {
                // Hard battery filter: ignore every app except YouTube, Instagram, Snapchat.
                if (pkg !in CONTENT_INSPECTED_PACKAGES) return
                inspectSupportedAppContent(pkg, now)
            }
        }
    }

    private fun inspectSupportedAppContent(pkg: String, nowMs: Long) {
        val root = rootInActiveWindow ?: return

        // 1. Short-form feed detection (Shorts / Reels / Spotlight)
        val shortPlatform = detectShortFormPlatform(pkg, root)
        if (shortPlatform != null) {
            val deltaSec = if (lastShortFormTickMs == 0L) 1 else ((nowMs - lastShortFormTickMs) / 1000L).toInt().coerceIn(0, 5)
            lastShortFormTickMs = nowMs
            val payload = JSONObject()
                .put("type", "ShortFormDetected")
                .put("platform", shortPlatform)
                .put("delta_seconds", deltaSec)
                .put("now_ms", nowMs)
                .toString()
            dispatchRustAction(StillNativeBridge.nativeOnAccessibilityEvent(payload))
            return
        }

        // 2. YouTube watch-page inspection throttled to 500ms
        if (pkg !in YOUTUBE_PACKAGES) return
        val elapsed = SystemClock.elapsedRealtime()
        if (elapsed - lastYtInspectMs < YT_INSPECT_THROTTLE_MS) return
        lastYtInspectMs = elapsed

        val collected = ArrayList<String>(MAX_EXTRACTED_STRINGS)
        var legacyChannel: String? = null
        var legacyTitle: String? = null
        var hasExpandedPlayer = false
        var hasSubscribe = false
        var hasCommentsOrShare = false

        val minPlayerPx = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            PLAYER_MIN_HEIGHT_DP,
            resources.displayMetrics
        ).toInt()
        val bounds = Rect()

        val queue = ArrayDeque<AccessibilityNodeInfo>()
        queue.add(root)

        while (queue.isNotEmpty() && collected.size < MAX_EXTRACTED_STRINGS) {
            val node = queue.removeFirst()
            val viewId = node.viewIdResourceName ?: ""

            if (!hasExpandedPlayer && (viewId.endsWith("player_view") || viewId.endsWith("watch_player"))) {
                node.getBoundsInScreen(bounds)
                if (bounds.height() > minPlayerPx) hasExpandedPlayer = true
            }

            val text = node.text?.toString()?.trim().orEmpty()
            val desc = node.contentDescription?.toString()?.trim().orEmpty()

            if (legacyChannel == null && (viewId.endsWith("channel_name") || viewId.endsWith("owner_name")) && text.isNotEmpty()) {
                legacyChannel = text
            }
            if (legacyTitle == null && (viewId.endsWith("title") || viewId.endsWith("video_title")) && text.isNotEmpty()) {
                legacyTitle = text
            }

            if (text.equals("Subscribe", true) || desc.startsWith("Subscribe to ", true)) hasSubscribe = true
            if (text.equals("Comments", true) || text.equals("Share", true) || desc.equals("Share", true)) hasCommentsOrShare = true

            if (text.isNotEmpty() && collected.size < MAX_EXTRACTED_STRINGS) collected.add(text)
            if (desc.isNotEmpty() && desc != text && collected.size < MAX_EXTRACTED_STRINGS) collected.add(desc)

            for (i in 0 until node.childCount) {
                val child = node.getChild(i) ?: continue
                queue.add(child)
            }
        }

        // Litho watch-page check: expanded player (> 140dp) OR Subscribe + Comments/Share fallback.
        if (!hasExpandedPlayer && !(hasSubscribe && hasCommentsOrShare)) {
            return
        }

        val arr = JSONArray()
        for (s in collected) arr.put(s)

        val payload = JSONObject()
            .put("type", "YouTubeWatchPage")
            .put("package_name", pkg)
            .put("legacy_channel", legacyChannel ?: JSONObject.NULL)
            .put("legacy_title", legacyTitle ?: JSONObject.NULL)
            .put("node_strings", arr)
            .put("now_ms", nowMs)
            .toString()

        dispatchRustAction(StillNativeBridge.nativeOnAccessibilityEvent(payload))
    }

    private fun detectShortFormPlatform(pkg: String, root: AccessibilityNodeInfo): String? {
        return when {
            pkg in YOUTUBE_PACKAGES -> {
                val found = root.findAccessibilityNodeInfosByViewId("$pkg:id/reel_recycler")
                if (!found.isNullOrEmpty()) "YouTubeShorts" else null
            }
            pkg == "com.instagram.android" -> {
                val found = root.findAccessibilityNodeInfosByViewId("com.instagram.android:id/clips_viewer_view_pager")
                if (!found.isNullOrEmpty()) "InstagramReels" else null
            }
            pkg == "com.snapchat.android" -> {
                val found = root.findAccessibilityNodeInfosByViewId("com.snapchat.android:id/spotlight_feed_container")
                if (!found.isNullOrEmpty()) "SnapchatSpotlight" else null
            }
            else -> null
        }
    }

    private fun dispatchRustAction(actionJson: String) {
        val obj = runCatching { JSONObject(actionJson) }.getOrNull() ?: return
        when (obj.optString("action")) {
            "TriggerQuietGuard" -> {
                val channel = obj.optString("channel")
                val title = obj.optString("title")
                val videoKey = obj.optString("video_key")
                val verdict = obj.optString("verdict")
                val delayMs = obj.optLong("delay_ms", 850L)
                val silentOnly = obj.optBoolean("silent_nudge_only", false)

                cancelPendingIntervention()
                val task = Runnable {
                    if (isScreenOff) return@Runnable
                    if (!silentOnly) {
                        pauseMediaPlayback()
                    }
                    LockOverlayActivity.launchQuietGuard(
                        applicationContext,
                        channel,
                        title,
                        videoKey,
                        verdict,
                        silentOnly
                    )
                }
                pendingIntervention = task
                mainHandler.postDelayed(task, delayMs)
            }

            "ExitShortForm" -> {
                val toast = obj.optString("toast_message", "Short-form feed paused.")
                performGlobalAction(GLOBAL_ACTION_BACK)
                LockOverlayActivity.showCalmToast(applicationContext, toast)
            }

            "ShowAppWarning80" -> {
                val label = obj.optString("app_label")
                val used = obj.optInt("used_minutes")
                val limit = obj.optInt("limit_minutes")
                LockOverlayActivity.showWarning80Banner(applicationContext, label, used, limit)
            }

            "ShowAppLock100" -> {
                val pkg = obj.optString("package_name")
                val label = obj.optString("app_label")
                val limit = obj.optInt("limit_minutes")
                LockOverlayActivity.launchAppGuardrail(applicationContext, pkg, label, limit)
            }
        }
    }

    private fun cancelPendingIntervention() {
        pendingIntervention?.let { mainHandler.removeCallbacks(it) }
        pendingIntervention = null
    }

    /**
     * Immediately pauses playback using KEYCODE_MEDIA_PAUSE + brief AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE.
     */
    fun pauseMediaPlayback() {
        val audio = getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        dispatchMediaKey(audio, KeyEvent.KEYCODE_MEDIA_PAUSE)
        val req = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
            )
            .build()
        audio.requestAudioFocus(req)
        mainHandler.postDelayed({ audio.abandonAudioFocusRequest(req) }, 350L)
    }

    fun resumeMediaPlayback() {
        val audio = getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        dispatchMediaKey(audio, KeyEvent.KEYCODE_MEDIA_PLAY)
    }

    /**
     * Complete Video Cancellation ("Back to Study"):
     * 1. Dispatches KEYCODE_MEDIA_STOP
     * 2. Exits the watch page (GLOBAL_ACTION_BACK)
     * 3. Automatically locates & clicks YouTube's miniplayer close button so audio never plays in background.
     */
    fun stopAndCloseYouTubeMiniplayer() {
        val audio = getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        if (audio != null) dispatchMediaKey(audio, KeyEvent.KEYCODE_MEDIA_STOP)

        performGlobalAction(GLOBAL_ACTION_BACK)
        mainHandler.postDelayed({
            val root = rootInActiveWindow ?: return@postDelayed
            clickMiniplayerCloseButton(root)
        }, 280L)
    }

    private fun clickMiniplayerCloseButton(root: AccessibilityNodeInfo): Boolean {
        val queue = ArrayDeque<AccessibilityNodeInfo>()
        queue.add(root)
        var inspected = 0
        while (queue.isNotEmpty() && inspected < 120) {
            val node = queue.removeFirst()
            inspected++
            val desc = node.contentDescription?.toString()?.lowercase(Locale.US).orEmpty()
            val id = node.viewIdResourceName?.lowercase(Locale.US).orEmpty()
            val isClose = id.contains("miniplayer_close") ||
                id.contains("close_button") ||
                desc == "close" ||
                desc == "close miniplayer" ||
                desc == "dismiss"
            if (isClose && node.isClickable) {
                return node.performAction(AccessibilityNodeInfo.ACTION_CLICK)
            }
            for (i in 0 until node.childCount) {
                node.getChild(i)?.let { queue.add(it) }
            }
        }
        return false
    }

    private fun dispatchMediaKey(audio: AudioManager, keyCode: Int) {
        val now = SystemClock.uptimeMillis()
        audio.dispatchMediaKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_DOWN, keyCode, 0))
        audio.dispatchMediaKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_UP, keyCode, 0))
    }

    private fun resolveAppLabel(pkg: String): String {
        return runCatching {
            val info = packageManager.getApplicationInfo(pkg, 0)
            packageManager.getApplicationLabel(info).toString()
        }.getOrDefault(pkg)
    }
}
