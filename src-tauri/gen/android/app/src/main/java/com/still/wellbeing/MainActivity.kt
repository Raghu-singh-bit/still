package com.still.wellbeing

import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import app.tauri.TauriActivity

/**
 * Thin Tauri v2 Android host activity exposing the 4-permission diagnostics bridge
 * to the offline OLED UI without adding any business logic in Kotlin.
 */
class MainActivity : TauriActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.statusBarColor = android.graphics.Color.parseColor("#09090B")
        window.navigationBarColor = android.graphics.Color.parseColor("#09090B")
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        webView.addJavascriptInterface(PermissionJsBridge(), "StillAndroidPermissions")
    }

    inner class PermissionJsBridge {
        @JavascriptInterface
        fun getPermissionStatus(): String = PermissionsHelper.statusJson(applicationContext)

        @JavascriptInterface
        fun openPermission(key: String) {
            PermissionsHelper.openPermissionSettings(applicationContext, key)
        }
    }
}
