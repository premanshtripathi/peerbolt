// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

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
import java.util.concurrent.atomic.AtomicLong

/**
 * Android Foreground Service for PeerBolt (§8.2, §9.4, Phase 5 #29 & Appendix C.2).
 *
 * - Declares `dataSync|connectedDevice` foregroundServiceType.
 * - Acquires `PARTIAL_WAKE_LOCK` and `WIFI_MODE_FULL_LOW_LATENCY` (API 29+) strictly
 *   while active, releasing both deterministically on STOP, `onTimeout`, and `onDestroy`.
 * - Guards `startForeground()` against `ForegroundServiceStartNotAllowedException` (API 31+).
 * - Renders live 1 Hz transfer progress (percentage, speed, ETA) with an inline Cancel action.
 * - Implements API 35+ `onTimeout(int, int)` checkpoint broadcast + clean `stopSelf`.
 */
class TransferService : Service() {

    companion object {
        private const val TAG = "PeerBoltFGS"
        const val CHANNEL_ID = "peerbolt_transfer_channel"
        const val NOTIFICATION_ID = 41330
        const val TIMEOUT_NOTIFICATION_ID = 53331
        const val ACTION_START = "in.premansh.peerbolt.action.START"
        const val ACTION_STOP = "in.premansh.peerbolt.action.STOP"
        const val ACTION_START_STANDBY = "in.premansh.peerbolt.action.START_STANDBY"
        const val ACTION_PAUSE_TRANSFER = "in.premansh.peerbolt.action.PAUSE_TRANSFER"
        const val ACTION_CANCEL_TRANSFER = "in.premansh.peerbolt.action.CANCEL_TRANSFER"
        const val ACTION_TIMEOUT_PAUSE = "in.premansh.peerbolt.action.TIMEOUT_PAUSE"
        const val ACTION_RESUME = "in.premansh.peerbolt.action.RESUME"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_CONTENT = "extra_content"
        const val EXTRA_PROGRESS = "extra_progress"
        const val EXTRA_MAX = "extra_max"
        const val EXTRA_INDETERMINATE = "extra_indeterminate"
        const val EXTRA_SESSION_ID = "extra_session_id"
        const val EXTRA_GENERATION = "extra_generation"
        // Safety cap on wake lock in case the process is never stopped cleanly (6 hours)
        private const val WAKE_LOCK_TIMEOUT_MS = 6L * 60L * 60L * 1000L

        private val notifLock = Any()
        private val serviceGeneration = AtomicLong(0L)

        @Volatile
        private var activeServiceRunning: Boolean = false

        fun beginGeneration(): Long = synchronized(notifLock) {
            serviceGeneration.incrementAndGet()
        }

        fun cancelCurrentGeneration(ctx: Context) = synchronized(notifLock) {
            serviceGeneration.incrementAndGet()
            activeServiceRunning = false
            try {
                val manager = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                manager?.cancel(NOTIFICATION_ID)
            } catch (e: Exception) {
                Log.w(TAG, "Failed to cancel transfer notification: ${e.message}")
            }
        }

        fun updateProgressIfRunning(
            ctx: Context,
            title: String,
            content: String,
            progress: Int,
            max: Int,
            indeterminate: Boolean,
            sessionId: Int
        ): Boolean = synchronized(notifLock) {
            if (!activeServiceRunning) return false
            return try {
                val manager = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                    ?: return false
                val notif = buildProgressNotification(
                    ctx = ctx,
                    title = title,
                    content = content,
                    progress = progress,
                    max = max,
                    indeterminate = indeterminate,
                    sessionId = sessionId,
                    includeCancelAction = true
                )
                manager.notify(NOTIFICATION_ID, notif)
                true
            } catch (e: Exception) {
                Log.w(TAG, "Failed to update transfer notification: ${e.message}")
                false
            }
        }

        private fun buildProgressNotification(
            ctx: Context,
            title: String,
            content: String,
            progress: Int,
            max: Int,
            indeterminate: Boolean,
            sessionId: Int,
            includeCancelAction: Boolean
        ): Notification {
            val pendingFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
            } else {
                PendingIntent.FLAG_UPDATE_CURRENT
            }

            val openIntent = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)?.apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            }
            val openPendingIntent = openIntent?.let {
                PendingIntent.getActivity(ctx, 100, it, pendingFlags)
            }

            val builder = NotificationCompat.Builder(ctx, CHANNEL_ID)
                .setContentTitle(title)
                .setContentText(content)
                .setSmallIcon(R.drawable.ic_stat_peerbolt)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setSilent(true)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)

            if (openPendingIntent != null) {
                builder.setContentIntent(openPendingIntent)
            }

            if (max > 0 || indeterminate) {
                val clampedProgress = progress.coerceIn(0, max.coerceAtLeast(1))
                builder.setProgress(max.coerceAtLeast(1), clampedProgress, indeterminate)
            }

            if (includeCancelAction) {
                val pauseIntent = Intent(ctx, TransferService::class.java).apply {
                    action = ACTION_PAUSE_TRANSFER
                    putExtra(EXTRA_SESSION_ID, sessionId)
                }
                val pausePendingIntent = PendingIntent.getService(
                    ctx,
                    102,
                    pauseIntent,
                    pendingFlags
                )
                builder.addAction(
                    android.R.drawable.ic_media_pause,
                    "Pause",
                    pausePendingIntent
                )

                val cancelIntent = Intent(ctx, TransferService::class.java).apply {
                    action = ACTION_CANCEL_TRANSFER
                    putExtra(EXTRA_SESSION_ID, sessionId)
                }
                val cancelPendingIntent = PendingIntent.getService(
                    ctx,
                    101,
                    cancelIntent,
                    pendingFlags
                )
                builder.addAction(
                    android.R.drawable.ic_menu_close_clear_cancel,
                    "Cancel",
                    cancelPendingIntent
                )
            }

            return builder.build()
        }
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
                    "PeerBolt:TransferWakeLock"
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
                wifiLock = wm?.createWifiLock(lockMode, "PeerBolt:TransferWifiLock")?.apply {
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

    private fun ensureForeground(
        title: String,
        content: String,
        progress: Int = 0,
        max: Int = 0,
        indeterminate: Boolean = true,
        sessionId: Int = 0,
        includeCancelAction: Boolean = true
    ): Boolean {
        val notification = buildProgressNotification(
            ctx = this,
            title = title,
            content = content,
            progress = progress,
            max = max,
            indeterminate = indeterminate,
            sessionId = sessionId,
            includeCancelAction = includeCancelAction
        )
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
            activeServiceRunning = true
            true
        } catch (e: Exception) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && e is ForegroundServiceStartNotAllowedException) {
                Log.w(TAG, "Foreground service start not allowed in background; degrading gracefully: ${e.message}")
            } else {
                Log.w(TAG, "startForeground failed; degrading gracefully: ${e.message}")
            }
            isForegroundStarted = false
            activeServiceRunning = false
            false
        }
    }

    private fun exitForeground() = synchronized(notifLock) {
        activeServiceRunning = false
        if (isForegroundStarted) {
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
        try {
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            manager?.cancel(NOTIFICATION_ID)
        } catch (e: Exception) {
            Log.w(TAG, "cancel(NOTIFICATION_ID) failed: ${e.message}")
        }
    }

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
        // Immediately promote in onCreate so a rapid stopService() before onStartCommand()
        // can never trigger ForegroundServiceDidNotStartInTimeException.
        if (ensureForeground("PeerBolt Active", "Preparing transfer...")) {
            acquireTransferLocks()
        }
    }

    @Volatile private var isStandbyMode: Boolean = false

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                isStandbyMode = false
                releaseTransferLocks()
                if (!isForegroundStarted) {
                    ensureForeground("PeerBolt", "Finishing transfer...", indeterminate = false, includeCancelAction = false)
                }
                exitForeground()
                stopSelf(startId)
                return START_NOT_STICKY
            }
            ACTION_PAUSE_TRANSFER, ACTION_CANCEL_TRANSFER -> {
                val deletePartial = intent.action == ACTION_CANCEL_TRANSFER
                val sessionId = intent.getIntExtra(EXTRA_SESSION_ID, 0)
                Log.i(TAG, "Notification ${if (deletePartial) "Cancel" else "Pause"} tapped for session=$sessionId")
                if (isForegroundStarted) {
                    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                    manager?.notify(
                        NOTIFICATION_ID,
                        buildProgressNotification(
                            ctx = this,
                            title = if (deletePartial) "Cancelling transfer..." else "Pausing transfer...",
                            content = if (deletePartial) "Removing incomplete partial files" else "Saving partial progress for resume",
                            progress = 0,
                            max = 0,
                            indeterminate = true,
                            sessionId = sessionId,
                            includeCancelAction = false
                        )
                    )
                }
                TransferPlatformPlugin.notifyNotificationCancel(sessionId, deletePartial)
                val cancelBroadcast = Intent(ACTION_CANCEL_TRANSFER).apply {
                    setPackage(packageName)
                    putExtra(EXTRA_SESSION_ID, sessionId)
                    putExtra("deletePartial", deletePartial)
                }
                sendBroadcast(cancelBroadcast)
                return START_NOT_STICKY
            }
            ACTION_START_STANDBY -> {
                isStandbyMode = true
                releaseTransferLocks()
                if (!ensureForeground("PeerBolt Ready", "Discoverable on local network", indeterminate = false, includeCancelAction = false)) {
                    isStandbyMode = false
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }
            ACTION_START, null -> {
                isStandbyMode = false
                val intentGen = intent?.getLongExtra(EXTRA_GENERATION, -1L) ?: -1L
                if (intentGen > 0L && intentGen != serviceGeneration.get()) {
                    Log.i(TAG, "Ignoring stale ACTION_START (gen=$intentGen, current=${serviceGeneration.get()})")
                    releaseTransferLocks()
                    exitForeground()
                    stopSelf(startId)
                    return START_NOT_STICKY
                }
                val title = intent?.getStringExtra(EXTRA_TITLE) ?: "PeerBolt Active"
                val content = intent?.getStringExtra(EXTRA_CONTENT) ?: "File transfer in progress..."
                val progress = intent?.getIntExtra(EXTRA_PROGRESS, 0) ?: 0
                val max = intent?.getIntExtra(EXTRA_MAX, 0) ?: 0
                val indeterminate = intent?.getBooleanExtra(EXTRA_INDETERMINATE, max <= 0) ?: true
                val sessionId = intent?.getIntExtra(EXTRA_SESSION_ID, 0) ?: 0
                if (ensureForeground(title, content, progress, max, indeterminate, sessionId)) {
                    acquireTransferLocks()
                } else {
                    releaseTransferLocks()
                    stopSelf(startId)
                }
            }
        }
        return START_NOT_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        if (!isForegroundStarted || isStandbyMode) {
            isStandbyMode = false
            releaseTransferLocks()
            exitForeground()
            stopSelf()
        }
        super.onTaskRemoved(rootIntent)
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

        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val timeoutNotification = buildTimeoutNotification()
        manager.notify(TIMEOUT_NOTIFICATION_ID, timeoutNotification)

        val pauseIntent = Intent(ACTION_TIMEOUT_PAUSE).apply {
            setPackage(packageName)
            putExtra("fgsType", fgsType)
            putExtra("startId", startId)
        }
        sendBroadcast(pauseIntent)

        exitForeground()
        stopSelf(startId)
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "PeerBolt Transfer Service",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Shows live transfer progress notifications and keeps connection alive"
                setShowBadge(false)
            }
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            manager.createNotificationChannel(channel)
        }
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
