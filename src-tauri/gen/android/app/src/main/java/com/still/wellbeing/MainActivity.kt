package com.still.wellbeing

import android.app.usage.UsageStatsManager
import android.content.Context
import android.graphics.Color
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

/**
 * Thin Tauri v2 Android host activity:
 * - Applies strict system-bar + display-cutout insets on OLED #09090B background
 *   so the top bar never overlaps the notch or status bar on Android 14/15.
 * - Exposes permission diagnostics and live UsageStats snapshot to the WebView.
 */
class MainActivity : TauriActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Keep content cleanly inside system bars & camera cutout on OLED black background
        WindowCompat.setDecorFitsSystemWindows(window, true)
        window.statusBarColor = Color.parseColor("#09090B")
        window.navigationBarColor = Color.parseColor("#09090B")

        val insetsController = WindowCompat.getInsetsController(window, window.decorView)
        insetsController.isAppearanceLightStatusBars = false
        insetsController.isAppearanceLightNavigationBars = false

        val contentView = findViewById<android.view.View>(android.R.id.content)
        contentView.setBackgroundColor(Color.parseColor("#09090B"))
        ViewCompat.setOnApplyWindowInsetsListener(contentView) { view, windowInsets ->
            val bars = windowInsets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsetsCompat.CONSUMED
        }
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        webView.setBackgroundColor(Color.parseColor("#09090B"))
        webView.addJavascriptInterface(PermissionJsBridge(), "StillAndroidPermissions")
    }

    inner class PermissionJsBridge {
        @JavascriptInterface
        fun getPermissionStatus(): String = PermissionsHelper.statusJson(applicationContext)

        @JavascriptInterface
        fun openPermission(key: String) {
            PermissionsHelper.openPermissionSettings(applicationContext, key)
        }

        @JavascriptInterface
        fun getTodayUsageJson(): String {
            if (!PermissionsHelper.hasUsageAccess(applicationContext)) {
                return "[]"
            }
            return runCatching {
                val usm = getSystemService(Context.USAGE_STATS_SERVICE) as? UsageStatsManager
                    ?: return@runCatching "[]"
                val cal = Calendar.getInstance().apply {
                    set(Calendar.HOUR_OF_DAY, 0)
                    set(Calendar.MINUTE, 0)
                    set(Calendar.SECOND, 0)
                    set(Calendar.MILLISECOND, 0)
                }
                val stats = usm.queryAndAggregateUsageStats(cal.timeInMillis, System.currentTimeMillis())
                    ?: return@runCatching "[]"

                val pm = packageManager
                val arr = JSONArray()
                val dateKey = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
                val syncArr = JSONArray()

                for ((pkg, entry) in stats) {
                    val secs = (entry.totalTimeInForeground / 1000L).toInt()
                    if (secs < 60 || pkg == packageName) continue
                    // Skip non-launchable system daemons
                    if (pm.getLaunchIntentForPackage(pkg) == null) continue
                    val label = runCatching {
                        pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString()
                    }.getOrDefault(pkg)

                    val obj = JSONObject()
                        .put("package_name", pkg)
                        .put("app_label", label)
                        .put("seconds", secs)
                    arr.put(obj)
                    syncArr.put(obj)
                }

                // Keep Rust engine in sync when UI opens
                runCatching {
                    StillNativeBridge.nativeSyncUsageSnapshot(dateKey, syncArr.toString())
                }

                arr.toString()
            }.getOrDefault("[]")
        }
    }
}
