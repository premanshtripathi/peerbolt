package `in`.premansh.straightsend

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.Toast

class ClipboardTileActivity : Activity() {
    private var handled = false
    private var launchedFromShareIntent = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val act = intent?.action
        if (act == Intent.ACTION_SEND ||
            act == Intent.ACTION_SEND_MULTIPLE ||
            (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && act == Intent.ACTION_PROCESS_TEXT)
        ) {
            launchedFromShareIntent = true
            handled = true
            handleIncomingShareIntent(intent)
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus || handled || launchedFromShareIntent) return
        handled = true
        window.decorView.post { handleFocusedClipboard() }
    }

    private fun handleIncomingShareIntent(srcIntent: Intent) {
        val uris = LinkedHashSet<Uri>()
        var sharedText: String? = null
        val act = srcIntent.action

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && act == Intent.ACTION_PROCESS_TEXT) {
            sharedText = srcIntent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)
                ?.toString()
                ?.takeIf { it.isNotBlank() }
        } else {
            if (act == Intent.ACTION_SEND) {
                val u = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    srcIntent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    srcIntent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri
                }
                if (u != null) uris.add(u)
            } else if (act == Intent.ACTION_SEND_MULTIPLE) {
                val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    srcIntent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    srcIntent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
                }
                if (list != null) uris.addAll(list)
            }
            srcIntent.clipData?.let { clip ->
                for (i in 0 until clip.itemCount) {
                    clip.getItemAt(i)?.uri?.let { uris.add(it) }
                }
            }
            sharedText = srcIntent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf { it.isNotBlank() }
        }

        val uriList = uris.toList()
        if (uriList.isEmpty() && sharedText == null) {
            Toast.makeText(applicationContext, "Nothing to share", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        if (!TransferPlatformPlugin.isEngineAttached()) {
            forwardToMainActivity(sharedText, uriList)
            finish()
            return
        }

        showTrustedChooser(
            text = sharedText,
            uris = uriList,
            isClipboard = uriList.isEmpty(),
            allowOpenAppFallback = true
        )
    }

    private fun handleFocusedClipboard() {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val clip = cm?.primaryClip
        if (clip == null || clip.itemCount == 0) {
            Toast.makeText(applicationContext, "Clipboard is empty", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        val uris = mutableListOf<Uri>()
        var firstText: String? = null
        for (i in 0 until clip.itemCount) {
            val item = clip.getItemAt(i) ?: continue
            item.uri?.let { uris.add(it) }
            if (firstText == null) {
                val t = item.text?.toString()?.takeIf { it.isNotBlank() }
                    ?: item.coerceToText(this)?.toString()?.takeIf { it.isNotBlank() }
                if (t != null) firstText = t
            }
        }

        if (uris.isEmpty() && firstText == null) {
            Toast.makeText(applicationContext, "Clipboard is empty", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        if (!TransferPlatformPlugin.isEngineAttached()) {
            forwardToMainActivity(firstText, uris)
            finish()
            return
        }

        showTrustedChooser(
            text = firstText,
            uris = uris,
            isClipboard = true,
            allowOpenAppFallback = false
        )
    }

    private fun showTrustedChooser(
     text: String?,
     uris: List<Uri>,
     isClipboard: Boolean,
     @Suppress("UNUSED_PARAMETER") allowOpenAppFallback: Boolean
 ) {
     val peers = TransferPlatformPlugin.getOnlineTrustedPeers()
     val preview = when {
         uris.size == 1 -> "1 item"
         uris.size > 1 -> "${uris.size} items"
         else -> {
             val clean = (text ?: "").replace(Regex("\\s+"), " ").trim()
             if (clean.length > 36) "\"${clean.substring(0, 36)}…\"" else "\"$clean\""
         }
     }

     val builder = AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
         .setNegativeButton("Cancel") { _, _ -> finish() }
         .setOnCancelListener { finish() }

     if (peers.isEmpty()) {
         builder
             .setTitle("Send $preview")
             .setMessage("No online trusted devices nearby.\nOpen Straight Send to send to another device.")
             .setPositiveButton("Open App") { _, _ ->
                 forwardToMainActivity(text, uris)
                 finish()
             }
     } else {
         val labels = peers.map { it.name }.toTypedArray()
         builder
             .setTitle("Send $preview to")
             .setItems(labels) { _, which ->
                 val target = peers[which]
                 Toast.makeText(applicationContext, "Sending to ${target.name}…", Toast.LENGTH_SHORT).show()
                 TransferPlatformPlugin.dispatchQuickClipboardSend(
                     peerId = target.peerId,
                     text = text,
                     uris = uris,
                     isClipboard = isClipboard
                 ) {
                     runOnUiThread { if (!isFinishing) finish() }
                 }
             }
             .setNeutralButton("Open App") { _, _ ->
                 forwardToMainActivity(text, uris)
                 finish()
             }
     }
     builder.show()
 }

    private fun forwardToMainActivity(text: String?, uris: List<Uri>) {
        val launch = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            if (uris.size > 1) {
                action = Intent.ACTION_SEND_MULTIPLE
                type = "*/*"
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris))
                val cd = ClipData.newRawUri("shared", uris[0])
                for (i in 1 until uris.size) cd.addItem(ClipData.Item(uris[i]))
                clipData = cd
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } else if (uris.size == 1) {
                action = Intent.ACTION_SEND
                type = contentResolver.getType(uris[0]) ?: "*/*"
                putExtra(Intent.EXTRA_STREAM, uris[0])
                clipData = ClipData.newRawUri("shared", uris[0])
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } else {
                action = Intent.ACTION_SEND
                type = "text/plain"
                putExtra(Intent.EXTRA_TEXT, text)
            }
            if (!text.isNullOrBlank()) {
                putExtra(Intent.EXTRA_TEXT, text)
            }
        }
        startActivity(launch)
    }
}
