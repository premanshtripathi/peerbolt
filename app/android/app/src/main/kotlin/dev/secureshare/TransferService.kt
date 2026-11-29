package dev.secureshare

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

/**
 * Android Foreground Service for SecureShare (§8.2, §9.4 & Appendix C.2).
 *
 * Declares `dataSync|connectedDevice` foregroundServiceType to prevent Android system kills
 * during multi-gigabyte background transfers. Implements API 35+ `onTimeout` checkpointing
 * and pause notification.
 */
class TransferService : Service() {

    companion object {
        const val CHANNEL_ID = "secureshare_transfer_channel"
        const val NOTIFICATION_ID = 53330
        const val TIMEOUT_NOTIFICATION_ID = 53331
        const val ACTION_START = "dev.secureshare.action.START"
        const val ACTION_STOP = "dev.secureshare.action.STOP"
        const val ACTION_TIMEOUT_PAUSE = "dev.secureshare.action.TIMEOUT_PAUSE"
        const val ACTION_RESUME = "dev.secureshare.action.RESUME"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_CONTENT = "extra_content"
    }

    private var isForegroundStarted = false

    private fun ensureForeground(title: String, content: String) {
        val notification = buildNotification(title, content)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val fgsType = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC or ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
            } else {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            }
            try {
                startForeground(NOTIFICATION_ID, notification, fgsType)
            } catch (_: SecurityException) {
                startForeground(
                    NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
                )
            }
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
        isForegroundStarted = true
    }

    private fun exitForeground() {
        if (!isForegroundStarted) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        isForegroundStarted = false
    }

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
        // Immediately promote in onCreate so a rapid stopService() before onStartCommand()
        // can never trigger ForegroundServiceDidNotStartInTimeException.
        ensureForeground("SecureShare Active", "Preparing transfer...")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                if (!isForegroundStarted) {
                    ensureForeground("SecureShare", "Finishing transfer...")
                }
                exitForeground()
                stopSelf(startId)
                return START_NOT_STICKY
            }
            ACTION_START, null -> {
                val title = intent?.getStringExtra(EXTRA_TITLE) ?: "SecureShare Active"
                val content = intent?.getStringExtra(EXTRA_CONTENT) ?: "File transfer in progress..."
                ensureForeground(title, content)
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        exitForeground()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /**
     * Android 15+ (API 35+) Foreground Service Timeout handler (§8.2).
     *
     * In Android 15, `dataSync` foreground services receive a maximum of 6 hours execution time per 24h.
     * When the limit is reached, the system calls `onTimeout`. The service triggers engine checkpoint/pause,
     * notifies the user with a resume prompt, and calls `stopSelf` within the deadline window.
     */
    override fun onTimeout(startId: Int, fgsType: Int) {
        // 1. Post notification: "Transfer paused by Android background time limit — tap to resume"
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val timeoutNotification = buildTimeoutNotification()
        manager.notify(TIMEOUT_NOTIFICATION_ID, timeoutNotification)

        // 2. Broadcast pause event to Flutter control plane and Rust engine
        val pauseIntent = Intent(ACTION_TIMEOUT_PAUSE).apply {
            setPackage(packageName)
            putExtra("fgsType", fgsType)
            putExtra("startId", startId)
        }
        sendBroadcast(pauseIntent)

        // 3. Stop foreground service within deadline to prevent system crash
        stopSelf(startId)
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "SecureShare Transfer Service",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Shows transfer notifications and keeps connection alive"
            }
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            manager.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(title: String, content: String): Notification {
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle(title)
            .setContentText(content)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    private fun buildTimeoutNotification(): Notification {
        val launchIntent = packageManager.getLaunchIntentForPackage(packageName)?.apply {
            action = ACTION_RESUME
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val pendingIntent = if (launchIntent != null) {
            PendingIntent.getActivity(
                this,
                0,
                launchIntent,
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT else PendingIntent.FLAG_UPDATE_CURRENT
            )
        } else {
            null
        }

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("Transfer Paused")
            .setContentText("Transfer paused by Android background time limit — tap to resume")
            .setSmallIcon(android.R.drawable.stat_sys_warning)
            .setAutoCancel(true)
            .setContentIntent(pendingIntent)
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .build()
    }
}
