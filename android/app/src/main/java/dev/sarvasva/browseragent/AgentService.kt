package dev.sarvasva.browseragent

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Foreground service while a task runs (Part 3 §5): keeps the process alive
 * when the app is in the background and shows status + Stop in the notification.
 */
class AgentService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val n = build(this, intent?.getStringExtra(EXTRA_TEXT) ?: "Agent kaam kar raha hai…", 0, 0)
        ServiceCompat.startForeground(
            this, ID_RUNNING, n,
            if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0,
        )
        return START_NOT_STICKY
    }

    companion object {
        const val CHANNEL = "agent"
        const val CHANNEL_ALERT = "agent_alert"
        const val ID_RUNNING = 1
        const val ID_ALERT = 2
        const val EXTRA_TEXT = "text"
        const val EXTRA_STOP = "stop"

        fun channels(ctx: Context) {
            val nm = ctx.getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Running task", NotificationManager.IMPORTANCE_LOW))
            nm.createNotificationChannel(NotificationChannel(CHANNEL_ALERT, "Approvals & results", NotificationManager.IMPORTANCE_HIGH))
        }

        private fun openIntent(ctx: Context, stop: Boolean): PendingIntent {
            val i = Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            if (stop) i.putExtra(EXTRA_STOP, true)
            return PendingIntent.getActivity(ctx, if (stop) 2 else 1, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }

        fun build(ctx: Context, text: String, step: Int, max: Int): Notification =
            NotificationCompat.Builder(ctx, CHANNEL)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle("Browser Agent" + if (max > 0) " · step $step/$max" else "")
                .setContentText(text)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(openIntent(ctx, false))
                .addAction(0, "Stop", openIntent(ctx, true))
                .apply { if (max > 0) setProgress(max, step, false) }
                .build()

        fun start(ctx: Context, goal: String) {
            channels(ctx)
            runCatching {
                ContextCompat.startForegroundService(ctx, Intent(ctx, AgentService::class.java).putExtra(EXTRA_TEXT, goal))
            }
        }

        fun update(ctx: Context, text: String, step: Int, max: Int) {
            runCatching { ctx.getSystemService(NotificationManager::class.java).notify(ID_RUNNING, build(ctx, text, step, max)) }
        }

        fun stop(ctx: Context) {
            ctx.stopService(Intent(ctx, AgentService::class.java))
        }

        private fun alert(ctx: Context, title: String, text: String) {
            channels(ctx)
            val n = NotificationCompat.Builder(ctx, CHANNEL_ALERT)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(title)
                .setContentText(text)
                .setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setAutoCancel(true)
                .setContentIntent(openIntent(ctx, false))
                .build()
            runCatching { ctx.getSystemService(NotificationManager::class.java).notify(ID_ALERT, n) }
        }

        fun notifyApproval(ctx: Context, preview: String) = alert(ctx, "⚠ Approval chahiye", preview)
        fun notifyDone(ctx: Context, ok: Boolean, summary: String) = alert(ctx, if (ok) "✓ Task complete" else "Task ruk gaya", summary)
    }
}
