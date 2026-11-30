package dev.secureshare

import android.app.ForegroundServiceStartNotAllowedException
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat

/**
 * Android Foreground Service for SecureShare (§8.2, §9.4 & Appendix C.2).
 *
 * - Declares `dataSync|connectedDevice` foregroundServiceType.
 * - Acquires `PARTIAL_WAKE_LOCK` and `WIFI_MODE_FULL_LOW_LATENCY` (API 29+) strictly
 *   while active, releasing both deterministically on STOP, `onTimeout`, and `onDestroy`.
 * - Guards `startForeground()` against `ForegroundServiceStartNotAllowedException` (API 31+).
 * - Implements API 35+ `onTimeout(int, int)` checkpoint broadcast + clean `stopSelf`.
 */
class TransferService : Service() {

    companion object {
        private const val TAG = "SecureShareFGS"
        const val CHANNEL_ID = "secureshare_transfer_channel"
        const val NOTIFICATION_ID = 53330
        const val TIMEOUT_NOTIFICATION_ID = 53331
        const val ACTION_START = "dev.secureshare.action.START"
        const val ACTION_STOP = "dev.secureshare.action.STOP"
        const val ACTION_TIMEOUT_PAUSE = "dev.secureshare.action.TIMEOUT_PAUSE"
        const val ACTION_RESUME = "dev.secureshare.action.RESUME"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_CONTENT = "extra_content"
        // Safety cap on wake lock in case the process is never stopped cleanly (6 hours)
        private const val WAKE_LOCK_TIMEOUT_MS = 6L * 60L * 60L * 1000L
    }

    private var isForegroundStarted = false
    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null

    private fun acquireTransferLocks() {
        try {
            if (wakeLock == null) {
                val pm = applicationContext.getSystemService(Context.POWER_SERVICE) as? PowerManager
                wakeLock = pm?.newWakeLock(
                    PowerManager.PARTIAL_WAKE_LOCK,
                    "SecureShare:TransferWakeLock"
                )?.apply {
                    setReferenceCounted(false)
                }
            }
            if (wakeLock?.isHeld != true) {
                wakeLock?.acquire(WAKE_LOCK_TIMEOUT_MS)
            }
        } catch (e: Exception) {
            Log.w(TAG, "Unable to acquire PARTIAL_WAKE_LOCK: ${e.message}")
        }

        try {
            if (wifiLock == null) {
                val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
                val lockMode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    WifiManager.WIFI_MODE_FULL_LOW_LATENCY
                } else {
                    @Suppress("DEPRECATION")
                    WifiManager.WIFI_MODE_FULL_HIGH_PERF
                }
                wifiLock = wm?.createWifiLock(lockMode, "SecureShare:TransferWifiLock")?.apply {
                    setReferenceCounted(false)
                }
            }
            if (wifiLock?.isHeld != true) {
                wifiLock?.acquire()
            }
        } catch (e: Exception) {
            Log.w(TAG, "Unable to acquire Wi-Fi lock: ${e.message}")
        }
    }

    private fun releaseTransferLocks() {
        try {
            if (wakeLock?.isHeld == true) {
                wakeLock?.release()
            }
        } catch (e: Exception) {
            Log.w(TAG, "Error releasing PARTIAL_WAKE_LOCK: ${e.message}")
        } finally {
            wakeLock = null
        }

        try {
            if (wifiLock?.isHeld == true) {
                wifiLock?.release()
            }
        } catch (e: Exception) {
            Log.w(TAG, "Error releasing Wi-Fi lock: ${e.message}")
        } finally {
            wifiLock = null
        }
    }

    private fun ensureForeground(title: String, content: String): Boolean {
        val notification = buildNotification(title, content)
        return try {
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
            true
        } catch (e: Exception) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && e is ForegroundServiceStartNotAllowedException) {
                Log.w(TAG, "Foreground service start not allowed in background; degrading gracefully: ${e.message}")
            } else {
                Log.w(TAG, "startForeground failed; degrading gracefully: ${e.message}")
            }
            isForegroundStarted = false
            false
        }
    }

    private fun exitForeground() {
        if (!isForegroundStarted) return
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } else {
                @Suppress("DEPRECATION")
                stopForeground(true)
            }
        } catch (e: Exception) {
            Log.w(TAG, "stopForeground failed: ${e.message}")
        } finally {
            isForegroundStarted = false
        }
    }

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
        // Immediately promote in onCreate so a rapid stopService() before onStartCommand()
        // can never trigger ForegroundServiceDidNotStartInTimeException.
        if (ensureForeground("SecureShare Active", "Preparing transfer...")) {
            acquireTransferLocks()
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                releaseTransferLocks()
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
                if (ensureForeground(title, content)) {
                    acquireTransferLocks()
                } else {
                    releaseTransferLocks()
                    stopSelf(startId)
                }
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        releaseTransferLocks()
        exitForeground()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /**
     * Android 15+ (API 35+) Foreground Service Timeout handler (§8.2).
     *
     * In Android 15+, `dataSync` foreground services receive a maximum of 6 hours per 24h.
     * When the limit is reached, the system calls `onTimeout`. Release locks, notify the user,
     * broadcast pause/checkpoint, and call `stopSelf` within the deadline window.
     */
    override fun onTimeout(startId: Int, fgsType: Int) {
        releaseTransferLocks()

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

        // 3. Stop foreground service cleanly within deadline to prevent system crash
        exitForeground()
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
