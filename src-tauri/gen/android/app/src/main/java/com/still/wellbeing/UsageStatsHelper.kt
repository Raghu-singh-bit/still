package com.still.wellbeing

import android.app.usage.UsageStatsManager
import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

/**
 * Off-main-thread UsageStatsManager helper with adaptive polling cadence:
 * - 45s normally
 * - 15s only after any capped app crosses 75% of its daily limit (computed in Rust)
 * - Automatically paused while screen is off.
 */
class UsageStatsHelper(private val context: Context) {

    private val executor = Executors.newSingleThreadScheduledExecutor()
    private var scheduledTask: ScheduledFuture<*>? = null

    @Volatile
    private var paused = false

    @Volatile
    private var currentIntervalMs = 45_000L

    fun start() {
        paused = false
        scheduleNext(0L)
    }

    fun pause() {
        paused = true
        scheduledTask?.cancel(false)
        scheduledTask = null
    }

    fun resume() {
        if (!paused) return
        paused = false
        scheduleNext(1_500L)
    }

    fun stop() {
        paused = true
        scheduledTask?.cancel(true)
        executor.shutdownNow()
    }

    private fun scheduleNext(delayMs: Long) {
        if (paused) return
        scheduledTask?.cancel(false)
        scheduledTask = executor.schedule({
            if (paused) return@schedule
            val nextInterval = runCatching { queryAndSyncTodayUsage() }.getOrDefault(45_000L)
            currentIntervalMs = nextInterval.coerceIn(15_000L, 45_000L)
            scheduleNext(currentIntervalMs)
        }, delayMs, TimeUnit.MILLISECONDS)
    }

    private fun queryAndSyncTodayUsage(): Long {
        val usm = context.getSystemService(Context.USAGE_STATS_SERVICE) as? UsageStatsManager
            ?: return 45_000L

        val cal = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }
        val startMs = cal.timeInMillis
        val endMs = System.currentTimeMillis()
        val stats = usm.queryAndAggregateUsageStats(startMs, endMs) ?: return 45_000L

        val pm = context.packageManager
        val arr = JSONArray()
        for ((pkg, entry) in stats) {
            val secs = (entry.totalTimeInForeground / 1000L).toInt()
            if (secs <= 0 || pkg == context.packageName) continue
            val label = runCatching {
                pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString()
            }.getOrDefault(pkg)

            arr.put(
                JSONObject()
                    .put("package_name", pkg)
                    .put("app_label", label)
                    .put("seconds", secs)
            )
        }

        val dateKey = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
        return StillNativeBridge.nativeSyncUsageSnapshot(dateKey, arr.toString())
    }
}
