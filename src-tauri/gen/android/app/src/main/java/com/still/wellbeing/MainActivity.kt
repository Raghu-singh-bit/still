package com.still.wellbeing

import android.graphics.Color
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Thin Tauri v2 Android host activity:
 * - Applies strict system-bar + display-cutout insets on OLED #09090B background
 *   so the top bar never overlaps the notch or status bar on Android 14/15.
 * - Exposes permission diagnostics and exact `queryEvents()` UsageStats JSON to the WebView.
 */
class MainActivity : TauriActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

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
                val usageJson = UsageStatsHelper.computeTodayUsageJson(applicationContext)
                val dateKey = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
                runCatching {
                    StillNativeBridge.nativeSyncUsageSnapshot(dateKey, usageJson)
                }
                usageJson
            }.getOrDefault("[]")
        }
    }
}
