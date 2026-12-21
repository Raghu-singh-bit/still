package com.still.wellbeing

import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.Context
import android.content.Intent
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
 * Off-main-thread UsageStatsManager helper with exact Digital Wellbeing–matching
 * `queryEvents()` session calculation (avoids the `queryAndAggregateUsageStats()`
 * double-counting bug across UTC/IST daily buckets) and adaptive 45s/15s polling.
 */
class UsageStatsHelper(private val context: Context) {

    companion object {
        /**
         * Computes exact foreground usage seconds for the given local `[startMs, endMs]` window
         * using `UsageEvents` (matching Google Digital Wellbeing's methodology).
         */
        fun computeExactWindowUsage(
            context: Context,
            startMs: Long,
            endMs: Long,
        ): JSONArray {
            val usm = context.getSystemService(Context.USAGE_STATS_SERVICE) as? UsageStatsManager
                ?: return JSONArray()

            // Query slightly before startMs so a session already open at midnight is captured accurately.
            val lookbackStart = (startMs - 4 * 60 * 60 * 1000L).coerceAtLeast(0L)
            val events = runCatching { usm.queryEvents(lookbackStart, endMs) }.getOrNull()
                ?: return JSONArray()

            val pm = context.packageManager
            val homePackages = resolveHomePackages(context)
            val totalsMs = HashMap<String, Long>()

            // Track open foreground start timestamp per package (and active screen state).
            val openSince = HashMap<String, Long>()
            var lastActivePkg: String? = null
            var screenInteractive = true

            val event = UsageEvents.Event()
            while (events.hasNextEvent()) {
                events.getNextEvent(event)
                val ts = event.timeStamp
                val pkg = event.packageName ?: continue

                when (event.eventType) {
                    UsageEvents.Event.SCREEN_NON_INTERACTIVE,
                    UsageEvents.Event.KEYGUARD_SHOWN -> {
                        // Close any open session when screen turns off or locks.
                        lastActivePkg?.let { active ->
                            closeSession(active, ts, startMs, endMs, openSince, totalsMs)
                        }
                        lastActivePkg = null
                        screenInteractive = false
                    }

                    UsageEvents.Event.SCREEN_INTERACTIVE,
                    UsageEvents.Event.KEYGUARD_HIDDEN -> {
                        screenInteractive = true
                    }

                    UsageEvents.Event.ACTIVITY_RESUMED -> {
                        // If a different app was open without a pause event, close it cleanly first.
                        if (lastActivePkg != null && lastActivePkg != pkg) {
                            closeSession(lastActivePkg!!, ts, startMs, endMs, openSince, totalsMs)
                        }
                        openSince[pkg] = ts
                        lastActivePkg = pkg
                        screenInteractive = true
                    }

                    UsageEvents.Event.ACTIVITY_PAUSED,
                    UsageEvents.Event.ACTIVITY_STOPPED -> {
                        closeSession(pkg, ts, startMs, endMs, openSince, totalsMs)
                        if (lastActivePkg == pkg) {
                            lastActivePkg = null
                        }
                    }
                }
            }

            // Close any session still open right now.
            if (screenInteractive && lastActivePkg != null) {
                closeSession(lastActivePkg!!, endMs, startMs, endMs, openSince, totalsMs)
            }

            val arr = JSONArray()
            for ((pkg, ms) in totalsMs) {
                val secs = (ms / 1000L).toInt()
                if (secs < 60) continue
                if (pkg == context.packageName) continue
                if (pkg in homePackages) continue
                if (pkg == "com.android.systemui") continue
                if (pm.getLaunchIntentForPackage(pkg) == null) continue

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
            return arr
        }

        fun computeTodayUsageJson(context: Context): String {
            val cal = Calendar.getInstance().apply {
                set(Calendar.HOUR_OF_DAY, 0)
                set(Calendar.MINUTE, 0)
                set(Calendar.SECOND, 0)
                set(Calendar.MILLISECOND, 0)
            }
            val startMs = cal.timeInMillis
            val endMs = System.currentTimeMillis()
            return computeExactWindowUsage(context, startMs, endMs).toString()
        }

        private fun closeSession(
            pkg: String,
            closeTs: Long,
            windowStart: Long,
            windowEnd: Long,
            openSince: HashMap<String, Long>,
            totalsMs: HashMap<String, Long>,
        ) {
            val rawStart = openSince.remove(pkg) ?: return
            val clampedStart = rawStart.coerceAtLeast(windowStart)
            val clampedEnd = closeTs.coerceAtMost(windowEnd)
            val duration = clampedEnd - clampedStart
            if (duration > 0L) {
                totalsMs[pkg] = (totalsMs[pkg] ?: 0L) + duration
            }
        }

        private fun resolveHomePackages(context: Context): Set<String> {
            return runCatching {
                val homeIntent = Intent(Intent.ACTION_MAIN).apply {
                    addCategory(Intent.CATEGORY_HOME)
                }
                context.packageManager
                    .queryIntentActivities(homeIntent, 0)
                    .mapNotNull { it.activityInfo?.packageName }
                    .toSet()
            }.getOrDefault(emptySet())
        }
    }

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
        val usageJson = computeTodayUsageJson(context)
        val dateKey = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
        return StillNativeBridge.nativeSyncUsageSnapshot(dateKey, usageJson)
    }
}
