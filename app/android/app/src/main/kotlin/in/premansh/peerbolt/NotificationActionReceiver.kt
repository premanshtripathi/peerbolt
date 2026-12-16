// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.core.app.NotificationManagerCompat

class NotificationActionReceiver : BroadcastReceiver() {
    companion object {
        const val ACTION_NOTIFICATION = "in.premansh.peerbolt.action.NOTIFICATION_ACTION"
        const val EXTRA_ACTION_ID = "actionId"
        const val EXTRA_SESSION_ID = "session"
        const val EXTRA_NOTIFICATION_ID = "notificationId"
        const val EXTRA_COPY_TEXT = "copyText"
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != ACTION_NOTIFICATION) return
        val actionId = intent.getStringExtra(EXTRA_ACTION_ID) ?: return
        val sessionId = intent.getIntExtra(EXTRA_SESSION_ID, 0)
        val notifId = intent.getIntExtra(EXTRA_NOTIFICATION_ID, 0)
        val copyText = intent.getStringExtra(EXTRA_COPY_TEXT)

        if (notifId != 0) {
            try { NotificationManagerCompat.from(context).cancel(notifId) } catch (_: Exception) {}
        }

        if (actionId == "copy" && !copyText.isNullOrEmpty()) {
            try {
                val cm = context.applicationContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("PeerBolt", copyText))
                Toast.makeText(context.applicationContext, "Copied to clipboard", Toast.LENGTH_SHORT).show()
            } catch (_: Exception) {}
        }

        TransferPlatformPlugin.notifyNotificationAction(actionId, sessionId, notifId, copyText)
    }
}
