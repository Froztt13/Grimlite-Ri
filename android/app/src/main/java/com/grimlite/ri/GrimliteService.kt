package com.grimlite.ri

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.content.ContextCompat
import java.util.concurrent.atomic.AtomicInteger

/**
 * Foreground keep-alive service + local ongoing notification + partial WakeLock while any
 * Grimlite Ri tab is logged in or running Bot, Maid, or Auto Attack in the background.
 */
class GrimliteService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null
    private var currentTitle: String = "Grimlite Ri"
    private var currentText: String = "Connected in background"
    private var currentHasBots: Boolean = false

    override fun onCreate() {
        super.onCreate()
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(
            NotificationChannel(
                CHANNEL_ID,
                "Grimlite Ri Background Session",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = "Keeps Grimlite Ri game connections and bots active while in the background"
                setShowBadge(false)
            },
        )
        val pm = getSystemService(PowerManager::class.java)
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "grimlite:keepalive").apply {
            setReferenceCounted(false)
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP_BOTS -> {
                Log.i(TAG, "Notification action: Stop All Bots")
                if (!MainActivity.nativeStopAllBots()) {
                    stopKeepAlive()
                    return START_NOT_STICKY
                }
                return START_STICKY
            }
            ACTION_QUIT_APP -> {
                Log.i(TAG, "Notification action: Quit Grimlite Ri")
                MainActivity.markQuitting()
                MainActivity.nativeStopAllBots()
                stopKeepAlive()
                MainActivity.quitApp()
                return START_NOT_STICKY
            }
            ACTION_STOP_SERVICE -> {
                stopKeepAlive()
                return START_NOT_STICKY
            }
        }

        val notification = synchronized(this) {
            intent?.getStringExtra(EXTRA_TITLE)?.let { currentTitle = it }
            intent?.getStringExtra(EXTRA_TEXT)?.let { currentText = it }
            if (intent?.hasExtra(EXTRA_HAS_BOTS) == true) {
                currentHasBots = intent.getBooleanExtra(EXTRA_HAS_BOTS, false)
            }
            buildNotification(currentTitle, currentText, currentHasBots)
        }

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(
                    NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
                )
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            activeInstance = this
            serviceRunning = true
            wakeLock?.let { wl ->
                if (!wl.isHeld) {
                    wl.acquire()
                }
            }
        } catch (e: Exception) {
            Log.w(TAG, "Failed to start foreground keep-alive service: $e")
        }

        return START_STICKY
    }

    private fun updateNotification(title: String, text: String, hasBots: Boolean) {
        val notification = synchronized(this) {
            currentTitle = title
            currentText = text
            currentHasBots = hasBots
            buildNotification(currentTitle, currentText, currentHasBots)
        }
        try {
            getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification)
        } catch (e: Exception) {
            Log.w(TAG, "Failed to update foreground notification: $e")
        }
    }

    private fun refreshCurrentNotification() {
        val notification = synchronized(this) {
            buildNotification(currentTitle, currentText, currentHasBots)
        }
        try {
            getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification)
        } catch (e: Exception) {
            Log.w(TAG, "Failed to refresh foreground notification: $e")
        }
    }

    private fun stopKeepAlive() {
        serviceRunning = false
        if (activeInstance === this) {
            activeInstance = null
        }
        try {
            wakeLock?.let { wl ->
                if (wl.isHeld) {
                    wl.release()
                }
            }
        } catch (_: Exception) {
        }
        try {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } catch (_: Exception) {
        }
        stopSelf()
    }

    override fun onDestroy() {
        serviceRunning = false
        if (activeInstance === this) {
            activeInstance = null
        }
        try {
            wakeLock?.let { wl ->
                if (wl.isHeld) {
                    wl.release()
                }
            }
        } catch (_: Exception) {
        }
        getSystemService(NotificationManager::class.java).cancel(NOTIFICATION_ID)
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            Log.i(TAG, "GrimliteService.onTrimMemory(level=$level) -> trimming GPU/shape caches")
            MainActivity.nativeTrimMemory(level)
        }
    }

    private fun buildNotification(title: String, text: String, hasBots: Boolean): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            1,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val quitIntent = PendingIntent.getService(
            this,
            3,
            Intent(this, GrimliteService::class.java).setAction(ACTION_QUIT_APP),
            PendingIntent.FLAG_IMMUTABLE,
        )

        val builder = Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(openIntent)
            .setOngoing(true)
            .setOnlyAlertOnce(true)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }

        if (hasBots) {
            val stopBotsIntent = PendingIntent.getService(
                this,
                2,
                Intent(this, GrimliteService::class.java).setAction(ACTION_STOP_BOTS),
                PendingIntent.FLAG_IMMUTABLE,
            )
            builder.addAction(Notification.Action.Builder(null, "Stop Bots", stopBotsIntent).build())
        }

        return builder
            .addAction(Notification.Action.Builder(null, "Quit", quitIntent).build())
            .build()
    }

    companion object {
        private const val TAG = "GrimliteRi"
        private const val CHANNEL_ID = "grimlite_botting"
        private const val ALERT_CHANNEL_ID = "grimlite_alerts"
        private const val NOTIFICATION_ID = 7101
        private const val ALERT_NOTIFICATION_BASE_ID = 7200
        private const val MAX_ALERT_SLOTS = 16

        private val alertSequence = AtomicInteger(0)

        private const val EXTRA_TITLE = "title"
        private const val EXTRA_TEXT = "text"
        private const val EXTRA_HAS_BOTS = "has_bots"

        const val ACTION_STOP_BOTS = "com.grimlite.ri.STOP_BOTS"
        const val ACTION_QUIT_APP = "com.grimlite.ri.QUIT_APP"
        private const val ACTION_STOP_SERVICE = "com.grimlite.ri.STOP_SERVICE"

        @Volatile
        private var serviceRunning = false

        @Volatile
        private var activeInstance: GrimliteService? = null

        fun refreshNotification() {
            activeInstance?.refreshCurrentNotification()
        }

        fun postAlert(context: Context, title: String, text: String) {
            val appCtx = context.applicationContext
            val nm = appCtx.getSystemService(NotificationManager::class.java) ?: return
            if (!nm.areNotificationsEnabled()) return

            nm.createNotificationChannel(
                NotificationChannel(
                    ALERT_CHANNEL_ID,
                    "Grimlite Ri Event Alerts",
                    NotificationManager.IMPORTANCE_HIGH,
                ).apply {
                    description =
                        "Alerts for disconnects, bot stops, whispers, whitelisted drops, and Game Staff detection"
                    setShowBadge(true)
                },
            )

            val openIntent = PendingIntent.getActivity(
                appCtx,
                10,
                Intent(appCtx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )

            val notification = Notification.Builder(appCtx, ALERT_CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(title)
                .setContentText(text)
                .setStyle(Notification.BigTextStyle().bigText(text))
                .setContentIntent(openIntent)
                .setAutoCancel(true)
                .build()

            val id = ALERT_NOTIFICATION_BASE_ID +
                (alertSequence.getAndIncrement() and Int.MAX_VALUE) % MAX_ALERT_SLOTS
            try {
                nm.notify(id, notification)
            } catch (e: Exception) {
                Log.w(TAG, "Failed to post alert notification: $e")
            }
        }

        fun update(
            context: Context,
            active: Boolean,
            hasBots: Boolean,
            title: String,
            text: String,
        ) {
            val appCtx = context.applicationContext
            if (active) {
                if (MainActivity.isQuitting) return
                val running = activeInstance
                if (running != null) {
                    running.updateNotification(title, text, hasBots)
                    return
                }
                val intent = Intent(appCtx, GrimliteService::class.java)
                    .putExtra(EXTRA_TITLE, title)
                    .putExtra(EXTRA_TEXT, text)
                    .putExtra(EXTRA_HAS_BOTS, hasBots)
                try {
                    ContextCompat.startForegroundService(appCtx, intent)
                    serviceRunning = true
                } catch (e: Exception) {
                    Log.w(TAG, "Unable to start foreground service: $e")
                }
            } else if (serviceRunning || activeInstance != null) {
                serviceRunning = false
                try {
                    appCtx.stopService(Intent(appCtx, GrimliteService::class.java))
                } catch (_: Exception) {
                }
            }
        }
    }
}
