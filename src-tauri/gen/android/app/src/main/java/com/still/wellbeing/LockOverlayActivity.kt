package com.still.wellbeing

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/**
 * Minimalist OLED #09090B overlay & banner host for:
 * - YouTube Quiet Guard (Back to Study / Mark "[Channel]" as Productive / Allow 5 minutes)
 * - Still Guardrail (100% Daily Limit Lock)
 * - Floating 80% Daily Limit amber banner & calm Shorts/Reels/Spotlight toast
 */
class LockOverlayActivity : Activity() {

    companion object {
        private const val EXTRA_MODE = "mode"
        private const val EXTRA_CHANNEL = "channel"
        private const val EXTRA_TITLE = "title"
        private const val EXTRA_VIDEO_KEY = "video_key"
        private const val EXTRA_VERDICT = "verdict"
        private const val EXTRA_APP_LABEL = "app_label"
        private const val EXTRA_LIMIT_MIN = "limit_min"

        private const val MODE_QUIET_GUARD = "quiet_guard"
        private const val MODE_APP_LOCK = "app_lock"

        fun launchQuietGuard(
            context: Context,
            channel: String,
            title: String,
            videoKey: String,
            verdict: String,
            silentNudgeOnly: Boolean,
        ) {
            if (silentNudgeOnly) {
                showCalmToast(context, "Still: $channel ($verdict) — stay mindful.")
                return
            }
            val intent = Intent(context, LockOverlayActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                putExtra(EXTRA_MODE, MODE_QUIET_GUARD)
                putExtra(EXTRA_CHANNEL, channel)
                putExtra(EXTRA_TITLE, title)
                putExtra(EXTRA_VIDEO_KEY, videoKey)
                putExtra(EXTRA_VERDICT, verdict)
            }
            context.startActivity(intent)
        }

        fun launchAppGuardrail(context: Context, packageName: String, appLabel: String, limitMinutes: Int) {
            val intent = Intent(context, LockOverlayActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                putExtra(EXTRA_MODE, MODE_APP_LOCK)
                putExtra(EXTRA_APP_LABEL, appLabel)
                putExtra(EXTRA_LIMIT_MIN, limitMinutes)
            }
            context.startActivity(intent)
        }

        fun showWarning80Banner(context: Context, appLabel: String, usedMin: Int, limitMin: Int) {
            showFloatingPill(
                context,
                text = "$appLabel · 80% Daily Limit ($usedMin / ${limitMin}m)",
                borderColor = Color.parseColor("#F59E0B"),
                accentColor = Color.parseColor("#F59E0B"),
                durationMs = 4_000L
            )
        }

        fun showCalmToast(context: Context, message: String) {
            showFloatingPill(
                context,
                text = message,
                borderColor = Color.parseColor("#27272A"),
                accentColor = Color.parseColor("#FAFAFA"),
                durationMs = 2_600L
            )
        }

        private fun showFloatingPill(
            context: Context,
            text: String,
            borderColor: Int,
            accentColor: Int,
            durationMs: Long,
        ) {
            if (!Settings.canDrawOverlays(context)) return
            val main = Handler(Looper.getMainLooper())
            main.post {
                val wm = context.getSystemService(Context.WINDOW_SERVICE) as? WindowManager ?: return@post
                val pill = TextView(context).apply {
                    this.text = text
                    setTextColor(accentColor)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    setPadding(40, 24, 40, 24)
                    background = GradientDrawable().apply {
                        setColor(Color.parseColor("#131316"))
                        setStroke(2, borderColor)
                        cornerRadius = 999f
                    }
                }
                val lp = WindowManager.LayoutParams(
                    WindowManager.LayoutParams.WRAP_CONTENT,
                    WindowManager.LayoutParams.WRAP_CONTENT,
                    WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL,
                    PixelFormat.TRANSLUCENT
                ).apply {
                    gravity = Gravity.TOP or Gravity.CENTER_HORIZONTAL
                    y = 96
                }
                runCatching { wm.addView(pill, lp) }
                main.postDelayed({ runCatching { wm.removeView(pill) } }, durationMs)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        renderOverlay(intent)
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        if (intent != null) renderOverlay(intent)
    }

    private fun renderOverlay(intent: Intent) {
        val mode = intent.getStringExtra(EXTRA_MODE) ?: MODE_QUIET_GUARD
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.parseColor("#09090B"))
            setPadding(72, 96, 72, 96)
        }

        if (mode == MODE_QUIET_GUARD) {
            val channel = intent.getStringExtra(EXTRA_CHANNEL).orEmpty().ifBlank { "This Channel" }
            val title = intent.getStringExtra(EXTRA_TITLE).orEmpty()
            val videoKey = intent.getStringExtra(EXTRA_VIDEO_KEY).orEmpty()
            val verdict = intent.getStringExtra(EXTRA_VERDICT).orEmpty()

            root.addView(makeLabel("STILL QUIET GUARD · ${verdict.uppercase()}", "#F87171", 11f))
            root.addView(makeSpacer(20))
            root.addView(makeLabel(channel, "#FAFAFA", 22f))
            if (title.isNotEmpty()) {
                root.addView(makeSpacer(8))
                root.addView(makeLabel(title, "#A1A1AA", 14f))
            }
            root.addView(makeSpacer(44))

            // 1. Back to Study (stops media + closes YouTube miniplayer)
            root.addView(makeButton("Back to Study", "#34D399", "#09090B") {
                StillNativeBridge.nativeOnQuietGuardAction(
                    JSONObject().put("action", "BackToStudy").toString()
                )
                finish()
                StillAccessibilityService.activeInstance?.stopAndCloseYouTubeMiniplayer()
            })
            root.addView(makeSpacer(16))

            // 2. Mark "[Channel]" as Productive
            root.addView(makeButton("Mark \"$channel\" as Productive", "#131316", "#FAFAFA", "#27272A") {
                StillNativeBridge.nativeOnQuietGuardAction(
                    JSONObject()
                        .put("action", "MarkChannelProductive")
                        .put("channel", channel)
                        .toString()
                )
                finish()
                StillAccessibilityService.activeInstance?.resumeMediaPlayback()
            })
            root.addView(makeSpacer(16))

            // 3. Allow 5 minutes
            root.addView(makeButton("Allow 5 minutes", "#09090B", "#A1A1AA", "#27272A") {
                StillNativeBridge.nativeOnQuietGuardAction(
                    JSONObject()
                        .put("action", "AllowFiveMinutes")
                        .put("video_key", videoKey)
                        .put("now_ms", System.currentTimeMillis())
                        .toString()
                )
                finish()
                StillAccessibilityService.activeInstance?.resumeMediaPlayback()
            })
        } else {
            val appLabel = intent.getStringExtra(EXTRA_APP_LABEL).orEmpty().ifBlank { "App" }
            val limitMin = intent.getIntExtra(EXTRA_LIMIT_MIN, 0)

            root.addView(makeLabel("STILL GUARDRAIL · 100% LIMIT", "#F59E0B", 11f))
            root.addView(makeSpacer(20))
            root.addView(makeLabel("$appLabel reached ${limitMin}m today", "#FAFAFA", 22f))
            root.addView(makeSpacer(12))
            root.addView(makeLabel("Take a breath and return to what matters.", "#A1A1AA", 14f))
            root.addView(makeSpacer(44))
            root.addView(makeButton("Return Home", "#FAFAFA", "#09090B") {
                val home = Intent(Intent.ACTION_MAIN).apply {
                    addCategory(Intent.CATEGORY_HOME)
                    flags = Intent.FLAG_ACTIVITY_NEW_TASK
                }
                startActivity(home)
                finish()
            })
        }

        setContentView(root)
    }

    private fun makeLabel(text: String, hex: String, sp: Float): TextView = TextView(this).apply {
        this.text = text
        setTextColor(Color.parseColor(hex))
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        gravity = Gravity.CENTER
    }

    private fun makeSpacer(heightPx: Int) = LinearLayout(this).apply {
        layoutParams = LinearLayout.LayoutParams(1, heightPx)
    }

    private fun makeButton(
        text: String,
        bgHex: String,
        fgHex: String,
        borderHex: String? = null,
        onClick: () -> Unit,
    ): TextView = TextView(this).apply {
        this.text = text
        setTextColor(Color.parseColor(fgHex))
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        gravity = Gravity.CENTER
        setPadding(48, 34, 48, 34)
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT
        )
        background = GradientDrawable().apply {
            setColor(Color.parseColor(bgHex))
            cornerRadius = 24f
            if (borderHex != null) setStroke(2, Color.parseColor(borderHex))
        }
        setOnClickListener { onClick() }
    }
}
