package com.still.wellbeing

import android.app.AppOpsManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import android.os.Process
import android.provider.Settings
import org.json.JSONObject

/**
 * Diagnostics & settings launcher for Still's EXACT 4 permissions:
 * 1. Usage Access
 * 2. Display Over Other Apps
 * 3. Unrestricted Battery
 * 4. Accessibility Service
 */
object PermissionsHelper {

    fun hasUsageAccess(context: Context): Boolean {
        val appOps = context.getSystemService(Context.APP_OPS_SERVICE) as? AppOpsManager ?: return false
        val mode = appOps.unsafeCheckOpNoThrow(
            AppOpsManager.OPSTR_GET_USAGE_STATS,
            Process.myUid(),
            context.packageName
        )
        return mode == AppOpsManager.MODE_ALLOWED
    }

    fun hasOverlayPermission(context: Context): Boolean = Settings.canDrawOverlays(context)

    fun hasUnrestrictedBattery(context: Context): Boolean {
        val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return false
        return pm.isIgnoringBatteryOptimizations(context.packageName)
    }

    fun hasAccessibilityService(context: Context): Boolean {
        val expected = ComponentName(context, StillAccessibilityService::class.java).flattenToString()
        val enabled = Settings.Secure.getString(
            context.contentResolver,
            Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES
        ).orEmpty()
        return enabled.split(':').any { it.equals(expected, ignoreCase = true) }
    }

    fun statusJson(context: Context): String = JSONObject()
        .put("usage_access", hasUsageAccess(context))
        .put("display_over_apps", hasOverlayPermission(context))
        .put("unrestricted_battery", hasUnrestrictedBattery(context))
        .put("accessibility_service", hasAccessibilityService(context))
        .toString()

    fun openPermissionSettings(context: Context, permissionKey: String) {
        val intent = when (permissionKey) {
            "usage_access" -> Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)
            "display_over_apps" -> Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                Uri.parse("package:${context.packageName}")
            )
            "unrestricted_battery" -> Intent(
                Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                Uri.parse("package:${context.packageName}")
            )
            "accessibility_service" -> Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
            else -> return
        }.apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(intent) }.onFailure {
            if (permissionKey == "unrestricted_battery") {
                val fallback = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                runCatching { context.startActivity(fallback) }
            }
        }
    }
}
