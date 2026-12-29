// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import androidx.core.content.pm.ShortcutManagerCompat
import android.content.Intent
import android.media.MediaScannerConnection
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.Uri
import android.net.wifi.ScanResult
import android.net.wifi.WifiInfo
import android.net.wifi.SoftApConfiguration
import android.net.wifi.WifiManager
import java.net.Inet4Address
import java.net.NetworkInterface
import android.net.wifi.p2p.WifiP2pConfig
import android.net.wifi.p2p.WifiP2pManager
import android.os.Build
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.system.Os
import android.system.OsConstants
import android.view.WindowManager
import android.provider.MediaStore
import android.content.ContentUris
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import io.flutter.plugin.common.PluginRegistry
import android.Manifest
import android.app.Activity
import android.app.ForegroundServiceStartNotAllowedException
import android.content.pm.PackageManager
import android.provider.Settings
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import android.app.DownloadManager
import android.os.Handler
import android.os.Looper
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import io.flutter.embedding.engine.plugins.activity.ActivityAware
import io.flutter.embedding.engine.plugins.activity.ActivityPluginBinding
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.MethodChannel.MethodCallHandler
import io.flutter.plugin.common.MethodChannel.Result
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.security.KeyStore
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android Native Platform Plugin for PeerBolt (§5.1, §8.2, §9.4 & Appendix C.2).
 *
 * Implements:
 * 1. Android Keystore AES-256-GCM hardware-backed KeyWrap (StrongBox with TEE fallback).
 * 2. Three-Tier Storage Router (Tier A POSIX + MediaScanner, Tier B MediaStore with 8 coroutines, Tier C Archive threshold).
 * 3. ConnectivityManager.NetworkCallback handle tracking and socket binding (`android_setsocknetwork`).
 * 4. Wi-Fi Direct 5 GHz group creation and MulticastLock.
 */
private typealias ChannelDict = Map<String, Any>
private typealias NotifAction = Pair<String, String>
data class TrustedPeerShortcutEntry(val peerId: String, val name: String, val online: Boolean, val trusted: Boolean)

class TransferPlatformPlugin :
    FlutterPlugin,
    MethodCallHandler,
    ActivityAware,
    PluginRegistry.ActivityResultListener,
    PluginRegistry.NewIntentListener,
    PluginRegistry.RequestPermissionsResultListener {
    private data class StagedFdEntry(
        val pfd: ParcelFileDescriptor,
        val name: String,
        val size: Long,
        val mtimeNs: Long
    )

    private sealed class ResolvedSourceItem {
        data class LocalPath(val path: String) : ResolvedSourceItem()
        data class StagedFd(
            val token: String,
            val name: String,
            val size: Long,
            val mtimeNs: Long
        ) : ResolvedSourceItem()
    }

    private var activityBinding: ActivityPluginBinding? = null
    private var pendingPickResult: Result? = null
    private var pendingRichPickResult: Result? = null
    private var pendingDirPickResult: Result? = null
    private var pendingNotifPermResult: Result? = null
    private var pendingNearbyPermResult: Result? = null
    private var pendingInitialShare: Map<String, Any?>? = null
    private var flutterReadyForShareEvents: Boolean = false
    private val stagedFds = ConcurrentHashMap<String, StagedFdEntry>()
    private var activity: Activity? = null
    private var localOnlyHotspotReservation: WifiManager.LocalOnlyHotspotReservation? = null
    private lateinit var channel: MethodChannel
    private var context: Context? = null
    private var pendingQrScanResult: Result? = null
    private var multicastLock: WifiManager.MulticastLock? = null
    private var wifiP2pManager: WifiP2pManager? = null
    private var wifiP2pChannel: WifiP2pManager.Channel? = null

    private var connectivityManager: ConnectivityManager? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private val trackedNetworks = CopyOnWriteArrayList<Network>()

    private val pluginScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val tierBPrecreateDispatcher = Dispatchers.IO.limitedParallelism(8)

    companion object {
        const val CHANNEL_NAME = "in.premansh.peerbolt/native"
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEYWRAP_ALIAS = "PeerBoltIdentityKeyWrap"
        private const val REQ_CODE_POST_NOTIFICATIONS = 9004
        private const val REQ_CODE_NEARBY_WIFI = 9005
        private const val REQ_CODE_SCAN_QR = 9006

        @Volatile
        private var activePluginRef: java.lang.ref.WeakReference<TransferPlatformPlugin>? = null
        private val onlineTrustedPeers = CopyOnWriteArrayList<TrustedPeerShortcutEntry>()

        fun isEngineAttached(): Boolean = activePluginRef?.get() != null

        fun getOnlineTrustedPeers(): List<TrustedPeerShortcutEntry> =
            onlineTrustedPeers.filter { it.online && it.trusted }

        fun dispatchQuickClipboardSend(
            peerId: String,
            text: String?,
            uris: List<Uri>,
            isClipboard: Boolean = true,
            onDispatched: (() -> Unit)? = null
        ) {
            val plugin = activePluginRef?.get()
            if (plugin == null) {
                onDispatched?.invoke()
                return
            }
            plugin.dispatchQuickClipboardSendInternal(peerId, text, uris, isClipboard, onDispatched)
        }

        fun notifyNotificationCancel(sessionId: Int, deletePartial: Boolean = false) {
            val plugin = activePluginRef?.get() ?: return
            Handler(Looper.getMainLooper()).post {
                try {
                    plugin.channel.invokeMethod(
                        "onNotificationCancel",
                        mapOf("session" to sessionId, "deletePartial" to deletePartial)
                    )
                } catch (_: Exception) {
                }
            }
        }

        fun notifyNotificationAction(
            actionId: String,
            sessionId: Int,
            notificationId: Int,
            copyText: String?
        ) {
            val plugin = activePluginRef?.get() ?: return
            Handler(Looper.getMainLooper()).post {
                try {
                    plugin.channel.invokeMethod(
                        "onNotificationAction",
                        mapOf(
                            "actionId" to actionId,
                            "session" to sessionId,
                            "id" to notificationId,
                            "copyText" to copyText
                        )
                    )
                } catch (_: Exception) {
                }
            }
        }
    }

    override fun onAttachedToEngine(flutterPluginBinding: FlutterPlugin.FlutterPluginBinding) {
        val ctx = flutterPluginBinding.applicationContext
        context = ctx
        channel = MethodChannel(flutterPluginBinding.binaryMessenger, CHANNEL_NAME)
        channel.setMethodCallHandler(this)
        activePluginRef = java.lang.ref.WeakReference(this)

        wifiP2pManager = ctx.getSystemService(Context.WIFI_P2P_SERVICE) as? WifiP2pManager
        wifiP2pChannel = wifiP2pManager?.initialize(ctx, ctx.mainLooper, null)

        setupNetworkCallback(ctx)
        clearPickerFallbackCacheInternal(ctx)
        ensureNotificationChannelsInternal(ctx)
        AndroidStorageBridge.register(ctx)
    }

    override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        if (activePluginRef?.get() === this) {
            activePluginRef = null
        }
        releaseAllStagedFdsInternal()
        channel.setMethodCallHandler(null)
        releaseMulticastLockInternal()
        stopLocalOnlyHotspotInternal()
        teardownNetworkCallback()
        context = null
    }

    override fun onMethodCall(call: MethodCall, result: Result) {
        when (call.method) {
            "acquireMulticastLock" -> acquireMulticastLockInternal(result)
            "isAllFilesAccessBuildEnabled" -> result.success(BuildConfig.ALL_FILES_ACCESS_ENABLED)
            "getDefaultScopedDownloadUri" -> {
                if (!BuildConfig.ALL_FILES_ACCESS_ENABLED && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    result.success(ScopedStorageHelper.DEFAULT_MEDIASTORE_ROOT)
                } else {
                    result.success(null)
                }
            }
            "scanQrCode" -> scanQrCodeInternal(
                title = call.argument<String>("title"),
                hint = call.argument<String>("hint"),
                result = result,
            )
            "hasStoragePermission" -> result.success(hasStoragePermissionInternal())
            "requestStoragePermission" -> requestStoragePermissionInternal(result)
            "getPublicDownloadsDir" -> result.success(getPublicDownloadsDirInternal())
            "pickFilesZeroCopy" -> pickFilesZeroCopyInternal(result)
            "pickFilesZeroCopyRich" -> pickFilesZeroCopyRichInternal(result)
            "detachStagedFds" -> {
                val tokens = call.argument<List<String>>("tokens") ?: emptyList()
                detachStagedFdsInternal(tokens, result)
            }
            "releaseStagedFds" -> {
                val tokens = call.argument<List<String>>("tokens") ?: emptyList()
                releaseStagedFdsInternal(tokens)
                result.success(true)
            }
            "readRichClipboard" -> readRichClipboardInternal(result)
            "writeClipboardText" -> writeClipboardTextInternal(call.argument<String>("text") ?: "", result)
            "writeClipboardImage" -> writeClipboardImageInternal(call.argument<String>("path") ?: "", result)
            "pickDirectoryZeroCopy" -> pickDirectoryZeroCopyInternal(result)
            "clearPickerCache" -> {
                context?.let { clearPickerFallbackCacheInternal(it) }
                result.success(true)
            }
            "getDeviceName" -> result.success(getDeviceNameInternal())
            "getOsVersion" -> result.success(getOsVersionInternal())
            "releaseMulticastLock" -> releaseMulticastLockInternal(result)
            "startForegroundTransferService" -> {
                val title = call.argument<String>("title") ?: "PeerBolt Active"
                val content = call.argument<String>("content") ?: "Transferring files..."
                val sessionId = (call.argument<Number>("session"))?.toInt() ?: 0
                startForegroundService(title, content, sessionId, result)
            }
            "updateForegroundTransferNotification" -> {
                val title = call.argument<String>("title") ?: "PeerBolt Active"
                val content = call.argument<String>("content") ?: "Transferring files..."
                val progress = (call.argument<Number>("progress"))?.toInt() ?: 0
                val max = (call.argument<Number>("max"))?.toInt() ?: 0
                val indeterminate = call.argument<Boolean>("indeterminate") ?: (max <= 0)
                val sessionId = (call.argument<Number>("session"))?.toInt() ?: 0
                val updated = context?.let {
                    TransferService.updateProgressIfRunning(
                        ctx = it,
                        title = title,
                        content = content,
                        progress = progress,
                        max = max,
                        indeterminate = indeterminate,
                        sessionId = sessionId
                    )
                } ?: false
                result.success(updated)
            }
            "showNotification" -> {
                val title = call.argument<String>("title") ?: "PeerBolt"
                val body = call.argument<String>("body") ?: ""
                val urgent = call.argument<Boolean>("urgent") ?: false
                val id = (call.argument<Number>("id"))?.toInt()
                    ?: ((System.currentTimeMillis() and 0x7FFF).toInt() + 54000)
                val sessionId = (call.argument<Number>("session"))?.toInt() ?: 0
                val copyText = call.argument<String>("copyText")
                val rawActions = (call.arguments as? Map<*, *>)?.get("actions") as? List<*> ?: emptyList<Any>()
                val actions = rawActions.mapNotNull { entry ->
                    val m = entry as? Map<*, *> ?: return@mapNotNull null
                    val aid = m["id"] as? String ?: return@mapNotNull null
                    val lbl = m["label"] as? String ?: return@mapNotNull null
                    aid to lbl
                }
                result.success(showOsNotificationInternal(title, body, urgent, id, sessionId, actions, copyText))
            }
            "syncAndroidTrustedPeers" -> {
                val raw = (call.arguments as? Map<*, *>)?.get("peers") as? List<*> ?: emptyList<Any>()
                syncAndroidTrustedPeersInternal(raw, result)
            }
            "dismissNotification" -> {
                val id = (call.argument<Number>("id"))?.toInt() ?: 0
                if (id != 0) {
                    context?.let { try { NotificationManagerCompat.from(it).cancel(id) } catch (_: Exception) {} }
                }
                result.success(true)
            }
            "hasNotificationPermission" -> result.success(hasNotificationPermissionInternal())
            "requestNotificationPermission" -> requestNotificationPermissionInternal(result)
            "hasNearbyWifiPermission" -> result.success(hasNearbyWifiPermissionInternal())
            "requestNearbyWifiPermission" -> requestNearbyWifiPermissionInternal(result)
            "isIgnoringBatteryOptimizations" -> result.success(isIgnoringBatteryOptimizationsInternal())
            "openBatteryOptimizationSettings" -> result.success(openBatteryOptimizationSettingsInternal())
            "getDeviceManufacturer" -> result.success(Build.MANUFACTURER ?: "")
            "consumeInitialShare" -> {
                flutterReadyForShareEvents = true
                val payload = pendingInitialShare
                pendingInitialShare = null
                result.success(payload)
            }
            "stopForegroundTransferService" -> stopForegroundService(result)
            "startStandbyDiscoveryService" -> startStandbyDiscoveryServiceInternal(result)
            "getThermalStatus" -> result.success(getThermalStatusInternal())
            "getAndroidWifiInfo" -> result.success(getAndroidWifiInfoInternal())
            "startLocalOnlyHotspot" -> startLocalOnlyHotspotInternal(result)
            "stopLocalOnlyHotspot" -> { stopLocalOnlyHotspotInternal(); result.success(true) }
            "setScreenDimmed" -> {
                val dim = call.argument<Boolean>("dim") ?: false
                setScreenDimmedInternal(dim, result)
            }
            "createWifiDirect5GhzGroup" -> createWifiDirect5GhzGroupInternal(result)
            "getActiveNetworkHandle" -> {
                val handle = getActiveNetworkHandleInternal()
                result.success(handle)
            }
            "bindSocketToNetwork" -> {
                val netHandle = (call.argument<Number>("netHandle"))?.toLong() ?: 0L
                val fd = (call.argument<Number>("fd"))?.toInt() ?: -1
                bindSocketToNetworkInternal(netHandle, fd, result)
            }
            "openMediaStoreDownloadFd" -> {
                val displayName = call.argument<String>("displayName") ?: "file.pbpart"
                val subdir = call.argument<String>("subdir") ?: ""
                openMediaStoreDownloadFdInternal(displayName, subdir, result)
            }
            "finalizeMediaStorePending" -> {
                val uriStr = call.argument<String>("uri")
                finalizeMediaStorePendingInternal(uriStr, result)
            }
            "precreateMediaStoreBatch" -> {
                val items = call.argument<List<Map<String, String>>>("items") ?: emptyList()
                precreateMediaStoreBatchInternal(items, result)
            }
            "shouldOfferArchiveFallback" -> {
                val fileCount = (call.argument<Number>("fileCount"))?.toInt() ?: 0
                val offer = shouldOfferArchiveFallbackInternal(fileCount)
                result.success(offer)
            }
            "openFile" -> {
                val path = call.argument<String>("path") ?: ""
                openFileInternal(path, result)
            }
            "openFolder" -> {
                val path = call.argument<String>("path") ?: ""
                openFolderInternal(path, result)
            }
            "openScopedFile" -> {
                val rootUri = call.argument<String>("rootUri") ?: ""
                val relativePath = call.argument<String>("relativePath") ?: ""
                openScopedFileInternal(rootUri, relativePath, result)
            }
            "listScopedReceivedFiles" -> {
                val rootUri = call.argument<String>("rootUri") ?: ""
                listScopedReceivedFilesInternal(rootUri, result)
            }
            "deleteScopedEntry" -> {
                val uri = call.argument<String>("uri") ?: ""
                deleteScopedEntryInternal(uri, result)
            }
            "saveStagedFileToScopedStorage" -> {
                val sourcePath = call.argument<String>("sourcePath") ?: ""
                val rootUri = call.argument<String>("rootUri") ?: ""
                val preferredFileName = call.argument<String>("preferredFileName")
                saveStagedFileToScopedStorageInternal(sourcePath, rootUri, preferredFileName, result)
            }
            "openUrl" -> {
                val url = call.argument<String>("url") ?: ""
                openUrlInternal(url, result)
            }
            "scanMediaFiles" -> {
                val paths = call.argument<List<String>>("paths") ?: emptyList()
                scanMediaFilesInternal(paths, result)
            }
            "wrapIdentityKey" -> {
                val rawKeyHex = call.argument<String>("rawKeyHex")
                if (rawKeyHex == null) {
                    result.error("INVALID_ARGS", "rawKeyHex required", null)
                } else {
                    wrapIdentityKeyInternal(rawKeyHex, result)
                }
            }
            "unwrapIdentityKey" -> {
                val wrappedHex = call.argument<String>("wrappedHex")
                if (wrappedHex == null) {
                    result.error("INVALID_ARGS", "wrappedHex required", null)
                } else {
                    unwrapIdentityKeyInternal(wrappedHex, result)
                }
            }
            "deleteIdentityKeyWrapKey" -> {
                deleteIdentityKeyWrapKeyInternal(result)
            }
            else -> result.notImplemented()
        }
    }

    // MARK: - Android Keystore AES-256-GCM KeyWrap (§5.1)

    private fun getExistingKeyStoreKey(): SecretKey? {
        val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
        if (!keyStore.containsAlias(KEYWRAP_ALIAS)) {
            return null
        }
        val entry = keyStore.getEntry(KEYWRAP_ALIAS, null) as? KeyStore.SecretKeyEntry
        return entry?.secretKey
    }

    private fun getOrCreateKeyStoreKey(): SecretKey {
        getExistingKeyStoreKey()?.let { return it }

        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val keyGenerator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)

        fun buildSpec(useStrongBox: Boolean): KeyGenParameterSpec {
            val builder = KeyGenParameterSpec.Builder(KEYWRAP_ALIAS, purposes)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && useStrongBox) {
                builder.setIsStrongBoxBacked(true)
            }
            return builder.build()
        }

        // Try StrongBox on API 28+, fallback to standard TEE on failure
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            try {
                keyGenerator.init(buildSpec(true))
                return keyGenerator.generateKey()
            } catch (_: Exception) {
                // StrongBox not available on this hardware; fall back to TEE
            }
        }

        keyGenerator.init(buildSpec(false))
        return keyGenerator.generateKey()
    }

    private fun wrapIdentityKeyInternal(rawKeyHex: String, result: Result) {
        try {
            val rawBytes = hexToBytes(rawKeyHex)
            if (rawBytes.size != 32) {
                result.error("INVALID_KEY_SIZE", "Expected 32 bytes raw key, got ${rawBytes.size}", null)
                return
            }
            val key = getOrCreateKeyStoreKey()
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key)
            val iv = cipher.iv // 12-byte GCM IV
            val ciphertext = cipher.doFinal(rawBytes)

            // Combined payload: [12-byte IV || ciphertext + 16-byte tag]
            val blob = ByteArray(iv.size + ciphertext.size)
            System.arraycopy(iv, 0, blob, 0, iv.size)
            System.arraycopy(ciphertext, 0, blob, iv.size, ciphertext.size)

            result.success(bytesToHex(blob))
        } catch (e: Exception) {
            result.error("KEYWRAP_ERROR", e.message, null)
        }
    }

    private fun unwrapIdentityKeyInternal(wrappedHex: String, result: Result) {
        try {
            val blob = hexToBytes(wrappedHex)
            if (blob.size < 28) { // 12 IV + 16 tag minimum
                result.error("INVALID_BLOB", "Blob too small for AES-GCM", null)
                return
            }
            val key = getExistingKeyStoreKey()
            if (key == null) {
                result.error(
                    "KEYWRAP_KEY_MISSING",
                    "Android Keystore wrapping key '$KEYWRAP_ALIAS' is missing",
                    null,
                )
                return
            }
            val iv = blob.copyOfRange(0, 12)
            val ciphertext = blob.copyOfRange(12, blob.size)

            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            val spec = GCMParameterSpec(128, iv)
            cipher.init(Cipher.DECRYPT_MODE, key, spec)
            val rawKey = cipher.doFinal(ciphertext)

            result.success(bytesToHex(rawKey))
        } catch (e: android.security.keystore.KeyPermanentlyInvalidatedException) {
            result.error("KEYWRAP_KEY_INVALIDATED", e.message ?: "Keystore key invalidated", null)
        } catch (e: android.security.keystore.UserNotAuthenticatedException) {
            result.error("KEYWRAP_AUTH_REQUIRED", e.message ?: "Device unlock required", null)
        } catch (e: javax.crypto.AEADBadTagException) {
            result.error(
                "KEYWRAP_TAG_MISMATCH",
                e.message ?: "Wrapped identity key does not match Android Keystore key",
                null,
            )
        } catch (e: Exception) {
            result.error("KEYUNWRAP_ERROR", e.message, null)
        }
    }

    private fun deleteIdentityKeyWrapKeyInternal(result: Result) {
        try {
            val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
            if (keyStore.containsAlias(KEYWRAP_ALIAS)) {
                keyStore.deleteEntry(KEYWRAP_ALIAS)
            }
            result.success(true)
        } catch (e: Exception) {
            result.error("KEYWRAP_DELETE_ERROR", e.message, null)
        }
    }

    // MARK: - Three-Tier Storage Router (§8.2)

    private fun hasTierAAccess(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Environment.isExternalStorageManager()
        } else {
            true
        }
    }

    private fun shouldOfferArchiveFallbackInternal(fileCount: Int): Boolean {
        // §8.2: Offer archive when file count exceeds 2,000 on SAF/MediaStore
        return fileCount > 2000 && !hasTierAAccess()
    }

    private fun openUrlInternal(rawUrl: String, result: Result) {
        val ctx = context ?: run {
            result.success(false)
            return
        }
        val uri = try {
            Uri.parse(rawUrl.trim())
        } catch (_: Exception) {
            result.success(false)
            return
        }
        val scheme = uri.scheme?.lowercase()
        if (scheme != "http" && scheme != "https") {
            result.success(false)
            return
        }
        try {
            val intent = Intent(Intent.ACTION_VIEW, uri).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
            result.success(true)
        } catch (_: Exception) {
            result.success(false)
        }
    }

    private fun openFileInternal(path: String, result: Result) {
        val ctx = context ?: run {
            result.success(false)
            return
        }
        try {
            val uri: Uri
            val mime: String
            if (ScopedStorageHelper.isContentUri(path)) {
                uri = Uri.parse(path)
                mime = ctx.contentResolver.getType(uri) ?: "*/*"
            } else {
                val file = File(path)
                if (!file.exists()) {
                    result.success(false)
                    return
                }
                uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", file)
                val ext = file.extension.lowercase()
                mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "*/*"
            }
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            try {
                ctx.startActivity(intent)
                result.success(true)
            } catch (_: Exception) {
                val fallback = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, "*/*")
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                ctx.startActivity(Intent.createChooser(fallback, "Open with").apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                })
                result.success(true)
            }
        } catch (e: Exception) {
            android.util.Log.e("PeerBoltOpen", "Failed opening $path", e)
            result.success(false)
        }
    }

    private fun openScopedFileInternal(rootUri: String, relativePath: String, result: Result) {
        val ctx = context ?: run {
            result.success(false)
            return
        }
        pluginScope.launch(Dispatchers.IO) {
            val uri = AndroidStorageBridge.get(ctx).resolveCompletedUri(rootUri, relativePath)
            withContext(Dispatchers.Main) {
                if (uri != null) {
                    openFileInternal(uri.toString(), result)
                } else {
                    result.success(false)
                }
            }
        }
    }

    private fun listScopedReceivedFilesInternal(rootUri: String, result: Result) {
        val ctx = context ?: run {
            result.success(emptyList<ScopedFileMap>())
            return
        }
        pluginScope.launch(Dispatchers.IO) {
            val entries = AndroidStorageBridge.get(ctx).listReceivedFiles(rootUri)
            withContext(Dispatchers.Main) {
                result.success(entries)
            }
        }
    }

    private fun deleteScopedEntryInternal(uri: String, result: Result) {
        val ctx = context ?: run {
            result.success(false)
            return
        }
        pluginScope.launch(Dispatchers.IO) {
            val deleted = AndroidStorageBridge.get(ctx).deleteScopedEntry(uri)
            withContext(Dispatchers.Main) {
                result.success(deleted)
            }
        }
    }

    private fun saveStagedFileToScopedStorageInternal(
        sourcePath: String,
        rootUri: String,
        preferredFileName: String?,
        result: Result,
    ) {
        val ctx = context ?: run {
            result.success(null)
            return
        }
        pluginScope.launch(Dispatchers.IO) {
            val savedUri = AndroidStorageBridge.get(ctx).saveStagedFile(sourcePath, rootUri, preferredFileName)
            withContext(Dispatchers.Main) {
                result.success(savedUri)
            }
        }
    }

    private fun openFolderInternal(path: String, result: Result) {
        val ctx = context ?: run {
            result.success(false)
            return
        }
        try {
            val extRoot = Environment.getExternalStorageDirectory().absolutePath
            val docUri = when {
                ScopedStorageHelper.isMediaStoreRoot(path) -> {
                    val docId = ScopedStorageHelper.mediaStoreFolderDocumentId(path)
                        ?: "primary:Download/PeerBolt"
                    DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", docId)
                }
                ScopedStorageHelper.isSafTreeRoot(path) -> {
                    val parsed = Uri.parse(path)
                    if (DocumentsContract.isTreeUri(parsed)) {
                        try {
                            DocumentsContract.buildDocumentUriUsingTree(
                                parsed,
                                DocumentsContract.getTreeDocumentId(parsed),
                            )
                        } catch (_: Exception) {
                            parsed
                        }
                    } else {
                        parsed
                    }
                }
                path.startsWith(extRoot) -> {
                    val rel = path.removePrefix(extRoot).trimStart('/')
                    DocumentsContract.buildDocumentUri(
                        "com.android.externalstorage.documents",
                        "primary:$rel"
                    )
                }
                else -> {
                    Uri.parse("content://com.android.externalstorage.documents/document/primary:Download")
                }
            }
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(docUri, DocumentsContract.Document.MIME_TYPE_DIR)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            try {
                ctx.startActivity(intent)
                result.success(true)
                return
            } catch (_: Exception) {}

            val dlIntent = Intent(DownloadManager.ACTION_VIEW_DOWNLOADS).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(dlIntent)
            result.success(true)
        } catch (e: Exception) {
            android.util.Log.e("PeerBoltOpen", "Failed opening folder $path", e)
            result.success(false)
        }
    }

    private fun scanMediaFilesInternal(paths: List<String>, result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        val uniquePaths = paths.asSequence().filter { it.isNotBlank() }.distinct().toList()
        if (uniquePaths.isEmpty()) {
            result.success(emptyMap<String, String>())
            return
        }

        // Process in sequential 64-file chunks so receiving 1,000+ photos never
        // floods Binder IPC or stalls the UI thread (#27).
        val chunks = uniquePaths.chunked(64)
        val mapped = mutableMapOf<String, String>()
        val mainHandler = Handler(Looper.getMainLooper())

        fun scanChunk(chunkIndex: Int) {
            if (chunkIndex >= chunks.size) {
                val snapshot = synchronized(mapped) { HashMap(mapped) }
                mainHandler.post { result.success(snapshot) }
                return
            }
            val batch = chunks[chunkIndex].toTypedArray()
            var remaining = batch.size
            MediaScannerConnection.scanFile(ctx, batch, null) { path, uri ->
                val doneWithChunk = synchronized(mapped) {
                    if (path != null && uri != null) {
                        mapped[path] = uri.toString()
                    }
                    --remaining == 0
                }
                if (doneWithChunk) {
                    mainHandler.post { scanChunk(chunkIndex + 1) }
                }
            }
        }

        scanChunk(0)
    }

    private fun openMediaStoreDownloadFdInternal(displayName: String, subdir: String, result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        try {
            val relativePath = if (subdir.isEmpty()) {
                "Download/PeerBolt"
            } else {
                "Download/PeerBolt/$subdir"
            }

            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, displayName)
                put(MediaStore.Downloads.RELATIVE_PATH, relativePath)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    put(MediaStore.Downloads.IS_PENDING, 1)
                }
            }

            val resolver = ctx.contentResolver
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: run {
                    result.error("INSERT_FAILED", "MediaStore.insert returned null", null)
                    return
                }

            val pfd = resolver.openFileDescriptor(uri, "rw")
                ?: run {
                    result.error("OPEN_FD_FAILED", "openFileDescriptor returned null", null)
                    return
                }

            val rawFd = pfd.detachFd() // Rust engine takes full ownership of raw FD
            result.success(mapOf("fd" to rawFd, "uri" to uri.toString()))
        } catch (e: Exception) {
            result.error("MEDIA_STORE_ERROR", e.message, null)
        }
    }

    private fun precreateMediaStoreBatchInternal(items: List<Map<String, String>>, result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }

        pluginScope.launch {
            try {
                val results = items.map { item ->
                    async(tierBPrecreateDispatcher) {
                        val displayName = item["displayName"] ?: "file.pbpart"
                        val subdir = item["subdir"] ?: ""
                        val relativePath = if (subdir.isEmpty()) "Download/PeerBolt" else "Download/PeerBolt/$subdir"

                        val values = ContentValues().apply {
                            put(MediaStore.Downloads.DISPLAY_NAME, displayName)
                            put(MediaStore.Downloads.RELATIVE_PATH, relativePath)
                            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                                put(MediaStore.Downloads.IS_PENDING, 1)
                            }
                        }

                        val resolver = ctx.contentResolver
                        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                        if (uri != null) {
                            val pfd = resolver.openFileDescriptor(uri, "rw")
                            val rawFd = pfd?.detachFd() ?: -1
                            mapOf("displayName" to displayName, "fd" to rawFd, "uri" to uri.toString())
                        } else {
                            mapOf("displayName" to displayName, "fd" to -1, "uri" to "")
                        }
                    }
                }.awaitAll()

                withContext(Dispatchers.Main) {
                    result.success(results)
                }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    result.error("PRECREATE_ERROR", e.message, null)
                }
            }
        }
    }

    private fun finalizeMediaStorePendingInternal(uriStr: String?, result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        if (uriStr == null) {
            result.error("NULL_URI", "URI cannot be null", null)
            return
        }
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val uri = Uri.parse(uriStr)
                val values = ContentValues().apply {
                    put(MediaStore.Downloads.IS_PENDING, 0)
                }
                ctx.contentResolver.update(uri, values, null, null)
            }
            result.success(true)
        } catch (e: Exception) {
            result.error("FINALIZE_ERROR", e.message, null)
        }
    }

    // MARK: - Network Callback & Socket Binding (§8.2)

    private fun setupNetworkCallback(ctx: Context) {
        val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
        connectivityManager = cm

        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                if (!trackedNetworks.contains(network)) {
                    trackedNetworks.add(network)
                }
            }

            override fun onLost(network: Network) {
                trackedNetworks.remove(network)
            }
        }
        networkCallback = cb

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                cm.registerDefaultNetworkCallback(cb)
            } else {
                val request = NetworkRequest.Builder()
                    .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                    .build()
                cm.registerNetworkCallback(request, cb)
            }
        } catch (e: Exception) {
            // Best effort network tracking
        }
    }

    private fun teardownNetworkCallback() {
        try {
            networkCallback?.let { connectivityManager?.unregisterNetworkCallback(it) }
        } catch (_: Exception) {}
        networkCallback = null
        trackedNetworks.clear()
    }

    private fun getActiveNetworkHandleInternal(): Long {
        val ctx = context ?: return 0L
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            val cm = connectivityManager ?: ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
            val active = cm.activeNetwork
            if (active != null) {
                return active.networkHandle
            }
            if (trackedNetworks.isNotEmpty()) {
                return trackedNetworks.first().networkHandle
            }
            for (net in cm.allNetworks) {
                val caps = cm.getNetworkCapabilities(net)
                if (caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true) {
                    return net.networkHandle
                }
            }
        }
        return 0L
    }

    private fun bindSocketToNetworkInternal(netHandle: Long, fd: Int, result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
            val targetNet = cm.allNetworks.firstOrNull { it.networkHandle == netHandle }
                ?: trackedNetworks.firstOrNull { it.networkHandle == netHandle }
            if (targetNet != null) {
                try {
                    val pfd = ParcelFileDescriptor.fromFd(fd)
                    targetNet.bindSocket(pfd.fileDescriptor)
                    result.success(true)
                    return
                } catch (e: Exception) {
                    result.error("BIND_SOCKET_ERROR", e.message, null)
                    return
                }
            }
        }
        result.error("NETWORK_NOT_FOUND", "Could not find Network matching handle: $netHandle", null)
    }

    // MARK: - Hardware Locks & Foreground Service

    private fun acquireMulticastLockInternal(result: Result? = null) {
        val ctx = context ?: run {
            result?.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        try {
            if (multicastLock == null) {
                val wifi = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
                multicastLock = wifi.createMulticastLock("PeerBoltMulticastLock").apply {
                    setReferenceCounted(true)
                }
            }
            if (multicastLock?.isHeld != true) {
                multicastLock?.acquire()
            }
            result?.success(true)
        } catch (e: Exception) {
            result?.error("MULTICAST_LOCK_ERROR", e.message, null)
        }
    }

    private fun releaseMulticastLockInternal(result: Result? = null) {
        try {
            if (multicastLock?.isHeld == true) {
                multicastLock?.release()
            }
            result?.success(true)
        } catch (e: Exception) {
            result?.error("MULTICAST_RELEASE_ERROR", e.message, null)
        }
    }

    private fun hasNotificationPermissionInternal(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return true
        val ctx = context ?: return false
        return ContextCompat.checkSelfPermission(
            ctx,
            Manifest.permission.POST_NOTIFICATIONS
        ) == PackageManager.PERMISSION_GRANTED
    }

    private fun requestNotificationPermissionInternal(result: Result) {
        if (hasNotificationPermissionInternal()) {
            result.success(true)
            return
        }
        val act = activity ?: run {
            result.success(false)
            return
        }
        pendingNotifPermResult?.success(false)
        pendingNotifPermResult = result
        ActivityCompat.requestPermissions(
            act,
            arrayOf(Manifest.permission.POST_NOTIFICATIONS),
            REQ_CODE_POST_NOTIFICATIONS
        )
    }

    private fun requiredNearbyWifiPermission(): String {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.NEARBY_WIFI_DEVICES
        } else {
            Manifest.permission.ACCESS_FINE_LOCATION
        }
    }

    private fun hasNearbyWifiPermissionInternal(): Boolean {
        val ctx = context ?: return false
        return ContextCompat.checkSelfPermission(
            ctx,
            requiredNearbyWifiPermission()
        ) == PackageManager.PERMISSION_GRANTED
    }

    private fun requestNearbyWifiPermissionInternal(result: Result) {
        if (hasNearbyWifiPermissionInternal()) {
            result.success(true)
            return
        }
        val act = activity ?: run {
            result.success(false)
            return
        }
        pendingNearbyPermResult?.success(false)
        pendingNearbyPermResult = result
        ActivityCompat.requestPermissions(
            act,
            arrayOf(requiredNearbyWifiPermission()),
            REQ_CODE_NEARBY_WIFI
        )
    }

    private fun isIgnoringBatteryOptimizationsInternal(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return true
        val ctx = context ?: return false
        val pm = ctx.getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return false
        return pm.isIgnoringBatteryOptimizations(ctx.packageName)
    }

    private fun openBatteryOptimizationSettingsInternal(): Boolean {
        val ctx = activity ?: context ?: return false
        val intents = listOf(
            Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
            Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", ctx.packageName, null)
            )
        )
        for (intent in intents) {
            try {
                if (activity == null) {
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                ctx.startActivity(intent)
                return true
            } catch (_: Exception) {
            }
        }
        return false
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ): Boolean {
        if (requestCode == REQ_CODE_POST_NOTIFICATIONS) {
            val res = pendingNotifPermResult ?: return true
            pendingNotifPermResult = null
            val granted = grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED
            res.success(granted)
            return true
        }
        if (requestCode == REQ_CODE_NEARBY_WIFI) {
            val res = pendingNearbyPermResult ?: return true
            pendingNearbyPermResult = null
            val granted = grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED
            res.success(granted)
            return true
        }
        return false
    }

    private fun startForegroundService(title: String, content: String, sessionId: Int, result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        try {
            val gen = TransferService.beginGeneration()
            val intent = Intent(ctx, TransferService::class.java).apply {
                action = TransferService.ACTION_START
                putExtra(TransferService.EXTRA_TITLE, title)
                putExtra(TransferService.EXTRA_CONTENT, content)
                putExtra(TransferService.EXTRA_SESSION_ID, sessionId)
                putExtra(TransferService.EXTRA_GENERATION, gen)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(intent)
            } else {
                ctx.startService(intent)
            }
            result.success(true)
        } catch (e: Exception) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && e is ForegroundServiceStartNotAllowedException) {
                // Background FGS start restricted on API 31+; degrade gracefully instead of crashing
                result.success(false)
            } else {
                result.error("FGS_START_ERROR", e.message, null)
            }
        }
    }

    private fun stopForegroundService(result: Result) {
        val ctx = context ?: run {
            result.error("NO_CONTEXT", "Context unavailable", null)
            return
        }
        try {
            TransferService.cancelCurrentGeneration(ctx)
            val intent = Intent(ctx, TransferService::class.java).apply {
                action = TransferService.ACTION_STOP
            }
            ctx.stopService(intent)
            result.success(true)
        } catch (e: Exception) {
            result.error("FGS_STOP_ERROR", e.message, null)
        }
    }

    private fun createWifiDirect5GhzGroupInternal(result: Result) {
        val p2pMgr = wifiP2pManager
        val p2pChan = wifiP2pChannel
        if (p2pMgr == null || p2pChan == null) {
            result.error("P2P_UNAVAILABLE", "Wi-Fi P2P not supported on this device", null)
            return
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val config = WifiP2pConfig.Builder()
                .setGroupOperatingBand(WifiP2pConfig.GROUP_OWNER_BAND_5GHZ)
                .build()

            p2pMgr.createGroup(p2pChan, config, object : WifiP2pManager.ActionListener {
                override fun onSuccess() {
                    result.success(mapOf("status" to "created", "band" to "5GHz"))
                }
                override fun onFailure(reason: Int) {
                    result.error("P2P_GROUP_FAILED", "Failed with reason: $reason", null)
                }
            })
        } else {
            p2pMgr.createGroup(p2pChan, object : WifiP2pManager.ActionListener {
                override fun onSuccess() {
                    result.success(mapOf("status" to "created", "band" to "default"))
                }
                override fun onFailure(reason: Int) {
                    result.error("P2P_GROUP_FAILED", "Failed with reason: $reason", null)
                }
            })
        }
    }

    private fun getThermalStatusInternal(): String {
        val ctx = context ?: return "none"
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return "none"
        val pm = ctx.applicationContext.getSystemService(Context.POWER_SERVICE) as? PowerManager
            ?: return "none"
        return when (pm.currentThermalStatus) {
            PowerManager.THERMAL_STATUS_NONE -> "none"
            PowerManager.THERMAL_STATUS_LIGHT -> "light"
            PowerManager.THERMAL_STATUS_MODERATE -> "moderate"
            PowerManager.THERMAL_STATUS_SEVERE -> "severe"
            PowerManager.THERMAL_STATUS_CRITICAL -> "critical"
            PowerManager.THERMAL_STATUS_EMERGENCY -> "emergency"
            PowerManager.THERMAL_STATUS_SHUTDOWN -> "shutdown"
            else -> "none"
        }
    }

    private fun setScreenDimmedInternal(dim: Boolean, result: Result) {
        val act = activity
        if (act == null) {
            result.success(false)
            return
        }
        act.runOnUiThread {
            try {
                val attrs = act.window.attributes
                attrs.screenBrightness = if (dim) {
                    0.02f
                } else {
                    WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
                }
                act.window.attributes = attrs
                result.success(true)
            } catch (_: Exception) {
                result.success(false)
            }
        }
    }

    // MARK: - Hex Helpers

    private fun hexToBytes(hex: String): ByteArray {
        val clean = hex.trim()
        val len = clean.length
        val data = ByteArray(len / 2)
        var i = 0
        while (i < len) {
            data[i / 2] = ((Character.digit(clean[i], 16) shl 4) + Character.digit(clean[i + 1], 16)).toByte()
            i += 2
        }
        return data
    }

    private fun bytesToHex(bytes: ByteArray): String {
        val sb = StringBuilder(bytes.size * 2)
        for (b in bytes) {
            sb.append(String.format("%02x", b))
        }
        return sb.toString()
    }

    // MARK: - ActivityAware & Public Downloads Storage Permission

    override fun onAttachedToActivity(binding: ActivityPluginBinding) {
        activity = binding.activity
        activityBinding = binding
        binding.addActivityResultListener(this)
        binding.addOnNewIntentListener(this)
        binding.addRequestPermissionsResultListener(this)
        handleIncomingIntent(binding.activity.intent, isWarmNewIntent = false)
    }

    override fun onDetachedFromActivityForConfigChanges() {
        activityBinding?.removeActivityResultListener(this)
        activityBinding?.removeOnNewIntentListener(this)
        activityBinding?.removeRequestPermissionsResultListener(this)
        activityBinding = null
        activity = null
    }

    override fun onReattachedToActivityForConfigChanges(binding: ActivityPluginBinding) {
        activity = binding.activity
        activityBinding = binding
        binding.addActivityResultListener(this)
        binding.addOnNewIntentListener(this)
        binding.addRequestPermissionsResultListener(this)
    }

    override fun onDetachedFromActivity() {
        activityBinding?.removeActivityResultListener(this)
        activityBinding?.removeOnNewIntentListener(this)
        activityBinding?.removeRequestPermissionsResultListener(this)
        activityBinding = null
        activity = null
    }

    override fun onNewIntent(intent: Intent): Boolean {
        activity?.intent = intent
        return handleIncomingIntent(intent, isWarmNewIntent = true)
    }

    private fun handleIncomingIntent(intent: Intent?, isWarmNewIntent: Boolean): Boolean {
        if (intent == null) return false
        val action = intent.action ?: return false

        if (action == NotificationActionReceiver.ACTION_NOTIFICATION) {
            val actionId = intent.getStringExtra(NotificationActionReceiver.EXTRA_ACTION_ID)
            val sessionId = intent.getIntExtra(NotificationActionReceiver.EXTRA_SESSION_ID, 0)
            val notifId = intent.getIntExtra(NotificationActionReceiver.EXTRA_NOTIFICATION_ID, 0)
            val copyText = intent.getStringExtra(NotificationActionReceiver.EXTRA_COPY_TEXT)
            intent.action = Intent.ACTION_MAIN
            if (notifId != 0) {
                context?.let { ctx ->
                    try { NotificationManagerCompat.from(ctx).cancel(notifId) } catch (_: Exception) {}
                }
            }
            if (!actionId.isNullOrEmpty()) {
                notifyNotificationAction(actionId, sessionId, notifId, copyText)
                return true
            }
            return false
        }

        if (action == Intent.ACTION_VIEW &&
            "peerbolt".equals(intent.data?.scheme, ignoreCase = true)
        ) {
            val qrUri = intent.dataString ?: return false
            intent.action = Intent.ACTION_MAIN
            intent.data = null
            deliverSharePayload(mapOf("paths" to emptyList<String>(), "text" to null, "qrUri" to qrUri), isWarmNewIntent)
            return true
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M &&
            action == Intent.ACTION_PROCESS_TEXT
        ) {
            val selectedText = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)
                ?.toString()
                ?.takeIf { it.isNotBlank() }
            intent.action = Intent.ACTION_MAIN
            intent.removeExtra(Intent.EXTRA_PROCESS_TEXT)
            if (selectedText == null) return false
            deliverSharePayload(
                mapOf("paths" to emptyList<String>(), "text" to selectedText, "qrUri" to null),
                isWarmNewIntent
            )
            return true
        }

        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) {
            return false
        }

        val uris = LinkedHashSet<Uri>()
        if (action == Intent.ACTION_SEND) {
            val streamUri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri
            }
            if (streamUri != null) uris.add(streamUri)
        } else {
            val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
            }
            if (list != null) uris.addAll(list)
        }

        val clip = intent.clipData
        if (clip != null) {
            for (i in 0 until clip.itemCount) {
                clip.getItemAt(i)?.uri?.let { uris.add(it) }
            }
        }

        val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf { it.isNotBlank() }

        // Prevent duplicate replay if Activity is recreated on rotation
        intent.action = Intent.ACTION_MAIN
        intent.removeExtra(Intent.EXTRA_STREAM)
        intent.removeExtra(Intent.EXTRA_TEXT)
        intent.clipData = null

        if (uris.isEmpty() && sharedText == null) return false

        val ctx = context ?: return false
        if (uris.isEmpty()) {
            deliverSharePayload(
                mapOf("paths" to emptyList<String>(), "text" to sharedText, "qrUri" to null),
                isWarmNewIntent
            )
            return true
        }

        pluginScope.launch(Dispatchers.IO) {
            val resolvedPaths = mutableListOf<String>()
            val seenPaths = mutableSetOf<String>()
            val fdRefs = mutableListOf<ChannelDict>()
            for (uri in uris) {
                when (val item = resolveUriZeroCopy(ctx, uri)) {
                    is ResolvedSourceItem.LocalPath -> {
                        if (seenPaths.add(item.path)) {
                            resolvedPaths.add(item.path)
                        }
                    }
                    is ResolvedSourceItem.StagedFd -> {
                        fdRefs.add(
                            mapOf(
                                "token" to item.token,
                                "name" to item.name,
                                "size" to item.size,
                                "mtimeNs" to item.mtimeNs
                            )
                        )
                    }
                    null -> {}
                }
            }
            val payload = mapOf(
                "paths" to resolvedPaths,
                "fdRefs" to fdRefs,
                "text" to sharedText,
                "qrUri" to null
            )
            withContext(Dispatchers.Main) {
                if (resolvedPaths.isNotEmpty() || fdRefs.isNotEmpty() || sharedText != null) {
                    deliverSharePayload(payload, isWarmNewIntent)
                }
            }
        }
        return true
    }

    private fun releasePayloadStagedFds(payload: Map<String, Any?>?) {
        val rawRefs = payload?.get("fdRefs") as? List<*> ?: return
        val tokens = rawRefs.mapNotNull { (it as? Map<*, *>)?.get("token")?.toString() }
        if (tokens.isNotEmpty()) {
            releaseStagedFdsInternal(tokens)
        }
    }

    private fun deliverSharePayload(payload: Map<String, Any?>, isWarmNewIntent: Boolean) {
        if (isWarmNewIntent || flutterReadyForShareEvents) {
            try {
                channel.invokeMethod("onSharedContent", payload)
            } catch (_: Exception) {
                releasePayloadStagedFds(pendingInitialShare)
                pendingInitialShare = payload
            }
        } else {
            releasePayloadStagedFds(pendingInitialShare)
            pendingInitialShare = payload
        }
    }

    private fun pickFilesZeroCopyInternal(result: Result) {
        val act = activity
        if (act == null) {
            result.error("NO_ACTIVITY", "Activity is not attached", null)
            return
        }
        pendingPickResult?.success(emptyList<String>())
        pendingPickResult = result

        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        act.startActivityForResult(intent, 9002)
    }

    private fun pickFilesZeroCopyRichInternal(result: Result) {
        val act = activity
        if (act == null) {
            result.error("NO_ACTIVITY", "Activity is not attached", null)
            return
        }
        pendingRichPickResult?.success(
            mapOf("paths" to emptyList<String>(), "fdRefs" to emptyList<ChannelDict>())
        )
        pendingRichPickResult = result

        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        act.startActivityForResult(intent, 9005)
    }

    private fun detachStagedFdsInternal(tokens: List<String>, result: Result) {
        if (tokens.isEmpty()) {
            result.success(emptyList<ChannelDict>())
            return
        }
        // Validate every token exists before detaching any descriptor to avoid partial leaks.
        val missing = tokens.filter { !stagedFds.containsKey(it) }
        if (missing.isNotEmpty()) {
            result.error("STAGED_FD_MISSING", "Missing staged FD token(s): ${missing.joinToString(",")}", null)
            return
        }

        val entries = mutableListOf<StagedFdEntry>()
        for (token in tokens) {
            val entry = stagedFds.remove(token)
            if (entry == null) {
                for (e in entries) {
                    try { e.pfd.close() } catch (_: Exception) {}
                }
                result.error("STAGED_FD_RACE", "Staged FD token already consumed: $token", null)
                return
            }
            entries.add(entry)
        }

        val detached = mutableListOf<ChannelDict>()
        try {
            for (entry in entries) {
                val rawFd = entry.pfd.detachFd()
                detached.add(
                    mapOf(
                        "fd" to rawFd,
                        "name" to entry.name,
                        "size" to entry.size,
                        "mtime_ns" to entry.mtimeNs
                    )
                )
            }
            result.success(detached)
        } catch (e: Exception) {
            for (item in detached) {
                val fd = (item["fd"] as? Number)?.toInt() ?: -1
                if (fd >= 0) {
                    try { ParcelFileDescriptor.adoptFd(fd).close() } catch (_: Exception) {}
                }
            }
            for (entry in entries) {
                try { entry.pfd.close() } catch (_: Exception) {}
            }
            result.error("DETACH_FD_FAILED", e.message, null)
        }
    }

    private fun releaseStagedFdsInternal(tokens: List<String>) {
        for (token in tokens) {
            val entry = stagedFds.remove(token) ?: continue
            try {
                entry.pfd.close()
            } catch (_: Exception) {}
        }
    }

    private fun releaseAllStagedFdsInternal() {
        val keys = stagedFds.keys.toList()
        releaseStagedFdsInternal(keys)
    }

    private fun writeClipboardImageInternal(path: String, result: Result) {
        val ctx = context?.applicationContext
        if (ctx == null || path.isEmpty()) {
            result.success(false)
            return
        }
        val file = File(path)
        if (!file.exists() || !file.isFile) {
            result.success(false)
            return
        }
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            try {
                val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                if (cm == null) {
                    result.success(false)
                    return@post
                }
                val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", file)
                val clip = android.content.ClipData.newUri(ctx.contentResolver, "PeerBolt Image", uri)
                cm.setPrimaryClip(clip)
                result.success(true)
            } catch (e: Exception) {
                android.util.Log.w("PeerBoltClip", "writeClipboardImage failed: ${e.message}")
                result.success(false)
            }
        }
    }

    private fun writeClipboardTextInternal(text: String, result: Result) {
        val ctx = context?.applicationContext
        if (ctx == null || text.isEmpty()) {
            result.success(false)
            return
        }
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            try {
                val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                if (cm == null) {
                    result.success(false)
                } else {
                    cm.setPrimaryClip(android.content.ClipData.newPlainText("PeerBolt", text))
                    result.success(true)
                }
            } catch (_: Exception) {
                result.success(false)
            }
        }
    }

    private fun readRichClipboardInternal(result: Result) {
        val ctx = context
        if (ctx == null) {
            result.success(mapOf("kind" to "empty"))
            return
        }
        val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val clip = cm?.primaryClip
        if (clip == null || clip.itemCount == 0) {
            result.success(mapOf("kind" to "empty"))
            return
        }

        val uris = mutableListOf<Uri>()
        var firstText: String? = null
        for (i in 0 until clip.itemCount) {
            val item = clip.getItemAt(i) ?: continue
            item.uri?.let { uris.add(it) }
            if (firstText == null) {
                val t = item.text?.toString()?.takeIf { it.isNotBlank() }
                    ?: item.coerceToText(ctx)?.toString()?.takeIf { it.isNotBlank() }
                if (t != null) firstText = t
            }
        }

        if (uris.isEmpty()) {
            if (firstText != null) {
                result.success(mapOf("kind" to "text", "text" to firstText))
            } else {
                result.success(mapOf("kind" to "empty"))
            }
            return
        }

        pluginScope.launch(Dispatchers.IO) {
            val resolvedPaths = mutableListOf<String>()
            val seenPaths = mutableSetOf<String>()
            val fdRefs = mutableListOf<ChannelDict>()
            for (uri in uris) {
                when (val item = resolveUriZeroCopy(ctx, uri)) {
                    is ResolvedSourceItem.LocalPath -> {
                        if (seenPaths.add(item.path)) {
                            resolvedPaths.add(item.path)
                        }
                    }
                    is ResolvedSourceItem.StagedFd -> {
                        fdRefs.add(
                            mapOf(
                                "token" to item.token,
                                "name" to item.name,
                                "size" to item.size,
                                "mtimeNs" to item.mtimeNs
                            )
                        )
                    }
                    null -> {}
                }
            }
            withContext(Dispatchers.Main) {
                if (resolvedPaths.isNotEmpty() || fdRefs.isNotEmpty()) {
                    result.success(
                        mapOf(
                            "kind" to "files",
                            "paths" to resolvedPaths,
                            "fdRefs" to fdRefs
                        )
                    )
                } else if (firstText != null) {
                    result.success(mapOf("kind" to "text", "text" to firstText))
                } else {
                    result.success(mapOf("kind" to "empty"))
                }
            }
        }
    }

    private fun getDeviceNameInternal(): String {
        val ctx = context
        if (ctx != null) {
            try {
                val globalName = Settings.Global.getString(ctx.contentResolver, "device_name")
                if (!globalName.isNullOrBlank()) return globalName.trim()
            } catch (_: Exception) {}
            try {
                val btName = Settings.Secure.getString(ctx.contentResolver, "bluetooth_name")
                if (!btName.isNullOrBlank()) return btName.trim()
            } catch (_: Exception) {}
        }
        val manufacturer = (Build.MANUFACTURER ?: "").trim()
        val model = (Build.MODEL ?: "").trim()
        if (model.isNotEmpty()) {
            if (manufacturer.isNotEmpty() && !model.startsWith(manufacturer, ignoreCase = true)) {
                val cap = manufacturer.replaceFirstChar { it.uppercase() }
                return "$cap $model"
            }
            return model
        }
        return "Android Device"
    }

    private fun getOsVersionInternal(): String {
        val release = (Build.VERSION.RELEASE ?: "").trim()
        return if (release.isNotEmpty()) "Android $release" else "Android"
    }

    /**
     * Ensures `/storage/emulated/0/Download/PeerBolt` exists on disk before launching
     * `ACTION_OPEN_DOCUMENT_TREE`. Android's DocumentsUI silently falls back to the storage
     * root if the folder referenced by `EXTRA_INITIAL_URI` does not yet exist.
     */
    private fun ensureDefaultPeerBoltDownloadDir(act: Activity): Boolean {
        return try {
            val downloadsDir = Environment.getExternalStoragePublicDirectory(
                Environment.DIRECTORY_DOWNLOADS
            )
            val peerBoltDir = File(downloadsDir, "PeerBolt")
            if (peerBoltDir.exists() && peerBoltDir.isDirectory) {
                return true
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val resolver = act.applicationContext.contentResolver
                val values = ContentValues().apply {
                    put(
                        MediaStore.MediaColumns.DISPLAY_NAME,
                        "peerbolt_init_${System.currentTimeMillis()}.tmp",
                    )
                    put(MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream")
                    put(
                        MediaStore.MediaColumns.RELATIVE_PATH,
                        "${Environment.DIRECTORY_DOWNLOADS}/PeerBolt/",
                    )
                    put(MediaStore.MediaColumns.IS_PENDING, 1)
                }
                val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                if (uri != null) {
                    try {
                        resolver.openFileDescriptor(uri, "w")?.close()
                    } catch (_: Exception) {
                    } finally {
                        try {
                            resolver.delete(uri, null, null)
                        } catch (_: Exception) {
                        }
                    }
                    return true
                }
                false
            } else {
                peerBoltDir.mkdirs() || peerBoltDir.isDirectory
            }
        } catch (e: Exception) {
            android.util.Log.w("PeerBoltPicker", "Could not pre-create Download/PeerBolt: ${e.message}")
            false
        }
    }

    private fun pickDirectoryZeroCopyInternal(result: Result) {
        val act = activity
        if (act == null) {
            result.error("NO_ACTIVITY", "Activity is not attached", null)
            return
        }
        pendingDirPickResult?.success(null)
        pendingDirPickResult = result

        val peerBoltDirReady = ensureDefaultPeerBoltDownloadDir(act)

        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(
                Intent.FLAG_GRANT_READ_URI_PERMISSION or
                    Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                    Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or
                    Intent.FLAG_GRANT_PREFIX_URI_PERMISSION
            )
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val initialDocId = if (peerBoltDirReady) "primary:Download/PeerBolt" else "primary:Download"
                val initialUri = DocumentsContract.buildDocumentUri(
                    "com.android.externalstorage.documents",
                    initialDocId,
                )
                putExtra(DocumentsContract.EXTRA_INITIAL_URI, initialUri)
            }
        }
        act.startActivityForResult(intent, 9003)
    }

    private fun resolveTreeUriToPath(uri: Uri): String? {
        android.util.Log.d("PeerBoltPicker", "Tree URI selected: $uri (authority=${uri.authority})")
        val docId = try {
            DocumentsContract.getTreeDocumentId(uri)
        } catch (_: Exception) {
            null
        }
        android.util.Log.d("PeerBoltPicker", "Tree docId: $docId")

        if ("com.android.providers.downloads.documents" == uri.authority) {
            if (docId != null && docId.startsWith("raw:")) {
                val rawDir = File(docId.removePrefix("raw:"))
                if (rawDir.exists() || rawDir.mkdirs()) return rawDir.absolutePath
            }
            val dl = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
            if (dl.exists() || dl.mkdirs()) return dl.absolutePath
        }

        if (docId == null) return null

        if (docId.startsWith("raw:")) {
            val rawDir = File(docId.removePrefix("raw:"))
            if (rawDir.exists() || rawDir.mkdirs()) return rawDir.absolutePath
        }

        val parts = docId.split(":", limit = 2)
        val vol = parts[0]
        val rel = if (parts.size > 1) parts[1] else ""
        val base = when {
            "primary".equals(vol, ignoreCase = true) ->
                Environment.getExternalStorageDirectory().absolutePath
            "home".equals(vol, ignoreCase = true) ->
                File(Environment.getExternalStorageDirectory(), Environment.DIRECTORY_DOCUMENTS).absolutePath
            else -> "/storage/$vol"
        }
        val dir = if (rel.isEmpty()) File(base) else File(base, rel)
        if (!dir.exists()) {
            dir.mkdirs()
        }
        val resolved = if (dir.exists() && dir.isDirectory) dir.absolutePath else null
        android.util.Log.d("PeerBoltPicker", "Resolved tree path: $resolved")
        return resolved
    }

    private fun scanQrCodeInternal(title: String?, hint: String?, result: Result) {
        val act = activity
        if (act == null) {
            result.error("NO_ACTIVITY", "Activity is not attached", null)
            return
        }
        pendingQrScanResult?.success(null)
        pendingQrScanResult = result
        val intent = Intent(act, QrScannerActivity::class.java).apply {
            if (!title.isNullOrBlank()) putExtra(QrScannerActivity.EXTRA_TITLE, title)
            if (!hint.isNullOrBlank()) putExtra(QrScannerActivity.EXTRA_HINT, hint)
        }
        act.startActivityForResult(intent, REQ_CODE_SCAN_QR)
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        if (requestCode == REQ_CODE_SCAN_QR) {
            val res = pendingQrScanResult ?: return true
            pendingQrScanResult = null
            if (resultCode == Activity.RESULT_OK) {
                res.success(data?.getStringExtra(QrScannerActivity.EXTRA_QR_RESULT))
            } else {
                res.success(null)
            }
            return true
        }
        if (requestCode == 9003) {
            val res = pendingDirPickResult ?: return true
            pendingDirPickResult = null
            val treeUri = data?.data
            if (resultCode != Activity.RESULT_OK || treeUri == null) {
                res.success(null)
                return true
            }
            if (!BuildConfig.ALL_FILES_ACCESS_ENABLED && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) {
                    android.util.Log.w("PeerBoltPicker", "Rejected non-local SAF authority: ${treeUri.authority}")
                    res.success(null)
                    return true
                }
                try {
                    val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                    context?.contentResolver?.takePersistableUriPermission(treeUri, flags)
                } catch (e: Exception) {
                    android.util.Log.w("PeerBoltPicker", "takePersistableUriPermission failed: ${e.message}")
                }
                res.success(treeUri.toString())
                return true
            }
            res.success(resolveTreeUriToPath(treeUri))
            return true
        }
        if (requestCode == 9005) {
            val res = pendingRichPickResult ?: return true
            pendingRichPickResult = null

            if (resultCode != Activity.RESULT_OK || data == null) {
                res.success(
                    mapOf("paths" to emptyList<String>(), "fdRefs" to emptyList<ChannelDict>())
                )
                return true
            }

            val uris = mutableListOf<Uri>()
            val clip = data.clipData
            if (clip != null) {
                for (i in 0 until clip.itemCount) {
                    clip.getItemAt(i)?.uri?.let { uris.add(it) }
                }
            } else {
                data.data?.let { uris.add(it) }
            }

            val ctx = context
            if (ctx == null) {
                res.success(
                    mapOf("paths" to emptyList<String>(), "fdRefs" to emptyList<ChannelDict>())
                )
                return true
            }

            pluginScope.launch(Dispatchers.IO) {
                val resolvedPaths = mutableListOf<String>()
                val seenPaths = mutableSetOf<String>()
                val fdRefs = mutableListOf<ChannelDict>()
                for (uri in uris) {
                    when (val item = resolveUriZeroCopy(ctx, uri)) {
                        is ResolvedSourceItem.LocalPath -> {
                            if (seenPaths.add(item.path)) {
                                resolvedPaths.add(item.path)
                            }
                        }
                        is ResolvedSourceItem.StagedFd -> {
                            fdRefs.add(
                                mapOf(
                                    "token" to item.token,
                                    "name" to item.name,
                                    "size" to item.size,
                                    "mtimeNs" to item.mtimeNs
                                )
                            )
                        }
                        null -> {}
                    }
                }
                withContext(Dispatchers.Main) {
                    res.success(mapOf("paths" to resolvedPaths, "fdRefs" to fdRefs))
                }
            }
            return true
        }

        if (requestCode != 9002) return false
        val res = pendingPickResult ?: return true
        pendingPickResult = null

        if (resultCode != Activity.RESULT_OK || data == null) {
            res.success(emptyList<String>())
            return true
        }

        val uris = mutableListOf<Uri>()
        val clip = data.clipData
        if (clip != null) {
            for (i in 0 until clip.itemCount) {
                clip.getItemAt(i)?.uri?.let { uris.add(it) }
            }
        } else {
            data.data?.let { uris.add(it) }
        }

        val ctx = context
        if (ctx == null) {
            res.success(emptyList<String>())
            return true
        }

        pluginScope.launch(Dispatchers.IO) {
            val resolved = uris.mapNotNull { resolveUriToRealPathOrCache(ctx, it) }
            withContext(Dispatchers.Main) {
                res.success(resolved)
            }
        }
        return true
    }

    private fun resolveUriToLocalPathOnly(ctx: Context, uri: Uri): String? {
        if ("file".equals(uri.scheme, ignoreCase = true)) {
            val p = uri.path ?: return null
            val f = File(p)
            return if (f.exists() && f.isFile && f.canRead()) f.absolutePath else null
        }

        if (DocumentsContract.isDocumentUri(ctx, uri)) {
            val docId = DocumentsContract.getDocumentId(uri)
            when (uri.authority) {
                "com.android.externalstorage.documents" -> {
                    val parts = docId.split(":", limit = 2)
                    if (parts.size == 2) {
                        val type = parts[0]
                        val relPath = parts[1]
                        val base = if ("primary".equals(type, ignoreCase = true)) {
                            Environment.getExternalStorageDirectory().absolutePath
                        } else {
                            "/storage/$type"
                        }
                        val candidate = File(base, relPath)
                        if (candidate.exists() && candidate.isFile && candidate.canRead()) {
                            return candidate.absolutePath
                        }
                    }
                }
                "com.android.providers.downloads.documents" -> {
                    if (docId.startsWith("raw:")) {
                        val raw = docId.removePrefix("raw:")
                        val f = File(raw)
                        if (f.exists() && f.isFile && f.canRead()) return raw
                    }
                    val numId = docId.removePrefix("msf:").toLongOrNull()
                    if (numId != null) {
                        val contentUri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                            ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, numId)
                        } else {
                            ContentUris.withAppendedId(Uri.parse("content://downloads/public_downloads"), numId)
                        }
                        queryDataColumn(ctx, contentUri, null, null)?.let { path ->
                            val f = File(path)
                            if (f.exists() && f.isFile && f.canRead()) return path
                        }
                    }
                }
                "com.android.providers.media.documents" -> {
                    val parts = docId.split(":", limit = 2)
                    if (parts.size == 2) {
                        val mediaType = parts[0]
                        val id = parts[1]
                        val contentUri: Uri? = when (mediaType) {
                            "image" -> MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                            "video" -> MediaStore.Video.Media.EXTERNAL_CONTENT_URI
                            "audio" -> MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
                            "document" -> MediaStore.Files.getContentUri("external")
                            else -> MediaStore.Files.getContentUri("external")
                        }
                        if (contentUri != null) {
                            queryDataColumn(ctx, contentUri, "_id=?", arrayOf(id))?.let { path ->
                                val f = File(path)
                                if (f.exists() && f.isFile && f.canRead()) return path
                            }
                        }
                    }
                }
            }
        }

        // Generic MediaStore _data lookup
        queryDataColumn(ctx, uri, null, null)?.let { path ->
            val f = File(path)
            if (f.exists() && f.isFile && f.canRead()) return path
        }

        return null
    }

    private fun tryStageSeekableFd(ctx: Context, uri: Uri): ResolvedSourceItem.StagedFd? {
        var pfd: ParcelFileDescriptor? = null
        try {
            pfd = ctx.contentResolver.openFileDescriptor(uri, "r") ?: return null
            val st = Os.fstat(pfd.fileDescriptor)
            // Must be a regular seekable file so Rust's concurrent pread works without ESPIPE
            if (!OsConstants.S_ISREG(st.st_mode)) {
                pfd.close()
                return null
            }
            Os.lseek(pfd.fileDescriptor, 0L, OsConstants.SEEK_CUR)

            var name = "shared_file_${System.currentTimeMillis()}"
            var queriedSize = -1L
            var mtimeNs = st.st_mtime * 1_000_000_000L
            ctx.contentResolver.query(
                uri,
                arrayOf(
                    OpenableColumns.DISPLAY_NAME,
                    OpenableColumns.SIZE,
                    DocumentsContract.Document.COLUMN_LAST_MODIFIED
                ),
                null,
                null,
                null
            )?.use { c ->
                if (c.moveToFirst()) {
                    val nameIdx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIdx >= 0 && !c.isNull(nameIdx)) {
                        c.getString(nameIdx)?.takeIf { it.isNotBlank() }?.let { name = it }
                    }
                    val sizeIdx = c.getColumnIndex(OpenableColumns.SIZE)
                    if (sizeIdx >= 0 && !c.isNull(sizeIdx)) {
                        queriedSize = c.getLong(sizeIdx)
                    }
                    val modIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)
                    if (modIdx >= 0 && !c.isNull(modIdx)) {
                        val ms = c.getLong(modIdx)
                        if (ms > 0L) mtimeNs = ms * 1_000_000L
                    }
                }
            }

            if (!name.substringAfterLast('/').contains('.')) {
                val mime = ctx.contentResolver.getType(uri)
                val ext = if (!mime.isNullOrBlank()) {
                    MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)
                } else null
                if (!ext.isNullOrBlank()) {
                    name = "$name.$ext"
                }
            }

            val statSize = st.st_size
            // Guard against broken virtual providers where fstat reports 0 bytes despite non-empty metadata
            if (statSize == 0L && queriedSize > 0L) {
                pfd.close()
                return null
            }
            val finalSize = if (statSize >= 0L) statSize else queriedSize.coerceAtLeast(0L)
            val token = UUID.randomUUID().toString()
            stagedFds[token] = StagedFdEntry(
                pfd = pfd,
                name = name,
                size = finalSize,
                mtimeNs = mtimeNs
            )
            pfd = null // Ownership transferred to stagedFds
            return ResolvedSourceItem.StagedFd(
                token = token,
                name = name,
                size = finalSize,
                mtimeNs = mtimeNs
            )
        } catch (_: Exception) {
            try { pfd?.close() } catch (_: Exception) {}
            return null
        }
    }

    /// Strict zero-copy URI resolution order:
    /// 1. Direct readable filesystem path (0 copy, 0 FD held)
    /// 2. Seekable regular `content://` ParcelFileDescriptor staged by token (0 copy, concurrent pread in Rust)
    /// 3. Last-resort cache copy ONLY for non-seekable virtual cloud pipes (e.g., Drive export streams)
    private fun resolveUriZeroCopy(ctx: Context, uri: Uri): ResolvedSourceItem? {
        resolveUriToLocalPathOnly(ctx, uri)?.let { return ResolvedSourceItem.LocalPath(it) }
        tryStageSeekableFd(ctx, uri)?.let { return it }
        copyUriToCacheFallback(ctx, uri)?.let { return ResolvedSourceItem.LocalPath(it) }
        return null
    }

    private fun resolveUriToRealPathOrCache(ctx: Context, uri: Uri): String? {
        resolveUriToLocalPathOnly(ctx, uri)?.let { return it }
        return copyUriToCacheFallback(ctx, uri)
    }

    private fun queryDataColumn(ctx: Context, uri: Uri, selection: String?, selectionArgs: Array<String>?): String? {
        return try {
            ctx.contentResolver.query(uri, arrayOf("_data"), selection, selectionArgs, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex("_data")
                    if (idx >= 0) cursor.getString(idx) else null
                } else null
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun copyUriToCacheFallback(ctx: Context, uri: Uri): String? {
        return try {
            var name = "shared_file_${System.currentTimeMillis()}"
            var lastModifiedMs: Long? = null
            ctx.contentResolver.query(
                uri,
                arrayOf(
                    OpenableColumns.DISPLAY_NAME,
                    DocumentsContract.Document.COLUMN_LAST_MODIFIED
                ),
                null,
                null,
                null
            )?.use { c ->
                if (c.moveToFirst()) {
                    val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) c.getString(idx)?.let { name = it }
                    val modIdx = c.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)
                    if (modIdx >= 0 && !c.isNull(modIdx)) {
                        val v = c.getLong(modIdx)
                        if (v > 0L) lastModifiedMs = v
                    }
                }
            }
            if (!name.substringAfterLast('/').contains('.')) {
                val mime = ctx.contentResolver.getType(uri)
                val ext = if (!mime.isNullOrBlank()) {
                    MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)
                } else null
                if (!ext.isNullOrBlank()) {
                    name = "$name.$ext"
                }
            }
            val dir = File(ctx.cacheDir, "pb_picker_fallback").apply { mkdirs() }
            val outFile = File(dir, name)
            ctx.contentResolver.openInputStream(uri)?.use { input ->
                outFile.outputStream().use { output ->
                    input.copyTo(output, bufferSize = 256 * 1024)
                }
            }
            if (lastModifiedMs != null && outFile.exists()) {
                outFile.setLastModified(lastModifiedMs)
            }
            if (outFile.exists()) outFile.absolutePath else null
        } catch (_: Exception) {
            null
        }
    }

    private fun clearPickerFallbackCacheInternal(ctx: Context) {
        try {
            val dir = File(ctx.cacheDir, "pb_picker_fallback")
            if (dir.exists()) {
                dir.deleteRecursively()
            }
        } catch (_: Exception) {
        }
    }

    private fun hasStoragePermissionInternal(): Boolean {
        val ctx = context ?: return false
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            BuildConfig.ALL_FILES_ACCESS_ENABLED && Environment.isExternalStorageManager()
        } else {
            ContextCompat.checkSelfPermission(
                ctx,
                Manifest.permission.WRITE_EXTERNAL_STORAGE
            ) == PackageManager.PERMISSION_GRANTED
        }
    }

    private fun requestStoragePermissionInternal(result: Result) {
        val ctx = context
        if (ctx == null) {
            result.success(false)
            return
        }
        if (hasStoragePermissionInternal()) {
            result.success(true)
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            if (!BuildConfig.ALL_FILES_ACCESS_ENABLED) {
                // Standardized Play/GitHub/F-Droid builds use Scoped Storage (zero MANAGE_EXTERNAL_STORAGE).
                result.success(false)
                return
            }
            try {
                val intent = Intent(
                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                    Uri.parse("package:${ctx.packageName}")
                )
                val act = activity
                if (act != null) {
                    act.startActivity(intent)
                } else {
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    ctx.startActivity(intent)
                }
            } catch (_: Exception) {
                val fallback = Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)
                fallback.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                ctx.startActivity(fallback)
            }
            result.success(false)
        } else {
            val act = activity
            if (act != null) {
                ActivityCompat.requestPermissions(
                    act,
                    arrayOf(
                        Manifest.permission.WRITE_EXTERNAL_STORAGE,
                        Manifest.permission.READ_EXTERNAL_STORAGE
                    ),
                    9001
                )
            }
            result.success(false)
        }
    }

    private fun ensureNotificationChannelsInternal(ctx: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val mgr = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return

        if (mgr.getNotificationChannel("peerbolt_alerts_v2") == null) {
            val ch = NotificationChannel(
                "peerbolt_alerts_v2",
                "PeerBolt Incoming Alerts",
                NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "Incoming file offers, pairing codes, clipboard drops, and transfer failures"
                lockscreenVisibility = android.app.Notification.VISIBILITY_PUBLIC
                enableVibration(true)
                val soundUri = android.media.RingtoneManager.getDefaultUri(
                    android.media.RingtoneManager.TYPE_NOTIFICATION
                )
                val attrs = android.media.AudioAttributes.Builder()
                    .setUsage(android.media.AudioAttributes.USAGE_NOTIFICATION)
                    .setContentType(android.media.AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
                setSound(soundUri, attrs)
            }
            mgr.createNotificationChannel(ch)
        }
        if (mgr.getNotificationChannel("peerbolt_info_v2") == null) {
            val ch = NotificationChannel(
                "peerbolt_info_v2",
                "PeerBolt Updates",
                NotificationManager.IMPORTANCE_DEFAULT
            ).apply {
                description = "Completed transfers, device pairing, and clipboard status"
                lockscreenVisibility = android.app.Notification.VISIBILITY_PUBLIC
            }
            mgr.createNotificationChannel(ch)
        }
    }

    private fun showOsNotificationInternal(
        title: String,
        body: String,
        urgent: Boolean,
        id: Int,
        sessionId: Int = 0,
        actions: List<NotifAction> = emptyList(),
        copyText: String? = null
    ): Boolean {
        val ctx = context ?: return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) !=
                PackageManager.PERMISSION_GRANTED
        ) {
            android.util.Log.w("PeerBoltNotif", "Skipping notification '$title': POST_NOTIFICATIONS not granted")
            return false
        }
        ensureNotificationChannelsInternal(ctx)
        val channelId = if (urgent) "peerbolt_alerts_v2" else "peerbolt_info_v2"
        val launchIntent = Intent(ctx, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
        val pendingIntent = PendingIntent.getActivity(ctx, id, launchIntent, piFlags)
        val builder = NotificationCompat.Builder(ctx, channelId)
            .setSmallIcon(R.drawable.ic_stat_peerbolt)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setAutoCancel(true)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setPriority(if (urgent) NotificationCompat.PRIORITY_HIGH else NotificationCompat.PRIORITY_DEFAULT)
            .setContentIntent(pendingIntent)
        if (urgent) {
            builder.setCategory(NotificationCompat.CATEGORY_MESSAGE)
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
                builder.setDefaults(NotificationCompat.DEFAULT_SOUND or NotificationCompat.DEFAULT_VIBRATE)
            }
        }
        val uiActions = setOf(
            "review", "open_file", "open_folder", "open_link", "open_clip",
            "open_trusted", "open_partials", "open_history"
        )
        actions.forEachIndexed { idx, (actionId, label) ->
            val isUiAction = uiActions.contains(actionId)
            val actIntent = if (isUiAction) {
                Intent(ctx, MainActivity::class.java).apply {
                    action = NotificationActionReceiver.ACTION_NOTIFICATION
                    flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_NEW_TASK
                    putExtra(NotificationActionReceiver.EXTRA_ACTION_ID, actionId)
                    putExtra(NotificationActionReceiver.EXTRA_SESSION_ID, sessionId)
                    putExtra(NotificationActionReceiver.EXTRA_NOTIFICATION_ID, id)
                    if (!copyText.isNullOrEmpty()) {
                        putExtra(NotificationActionReceiver.EXTRA_COPY_TEXT, copyText)
                    }
                }
            } else {
                Intent(ctx, NotificationActionReceiver::class.java).apply {
                    action = NotificationActionReceiver.ACTION_NOTIFICATION
                    putExtra(NotificationActionReceiver.EXTRA_ACTION_ID, actionId)
                    putExtra(NotificationActionReceiver.EXTRA_SESSION_ID, sessionId)
                    putExtra(NotificationActionReceiver.EXTRA_NOTIFICATION_ID, id)
                    if (!copyText.isNullOrEmpty()) {
                        putExtra(NotificationActionReceiver.EXTRA_COPY_TEXT, copyText)
                    }
                }
            }
            val actPi = if (isUiAction) {
                PendingIntent.getActivity(ctx, id * 10 + idx + 1, actIntent, piFlags)
            } else {
                PendingIntent.getBroadcast(ctx, id * 10 + idx + 1, actIntent, piFlags)
            }
            builder.addAction(0, label, actPi)
        }
        return try {
            NotificationManagerCompat.from(ctx).notify(id, builder.build())
            true
        } catch (e: SecurityException) {
            android.util.Log.e("PeerBoltNotif", "Notification post failed: ${e.message}")
            false
        }
    }

    private fun startStandbyDiscoveryServiceInternal(result: Result) {
        val ctx = context ?: run {
            result.success(false)
            return
        }
        try {
            val intent = Intent(ctx, TransferService::class.java).apply {
                action = TransferService.ACTION_START_STANDBY
            }
            ContextCompat.startForegroundService(ctx, intent)
            result.success(true)
        } catch (_: Exception) {
            result.success(false)
        }
    }

    private var clearedLegacyShortcuts = false

    private fun syncAndroidTrustedPeersInternal(raw: List<*>, result: Result) {
        val entries = raw.mapNotNull { item ->
            val m = item as? Map<*, *> ?: return@mapNotNull null
            val peerId = (m["peerId"] as? String)?.takeIf { it.isNotBlank() } ?: return@mapNotNull null
            val name = (m["name"] as? String)?.takeIf { it.isNotBlank() } ?: "Nearby Device"
            val online = (m["online"] as? Boolean) ?: false
            val trusted = (m["trusted"] as? Boolean) ?: true
            TrustedPeerShortcutEntry(peerId, name, online, trusted)
        }
        onlineTrustedPeers.clear()
        onlineTrustedPeers.addAll(entries.filter { it.online }.sortedByDescending { it.trusted })

        if (!clearedLegacyShortcuts) {
            clearedLegacyShortcuts = true
            context?.applicationContext?.let { ctx ->
                pluginScope.launch(Dispatchers.IO) {
                    try {
                        val stale = ShortcutManagerCompat.getDynamicShortcuts(ctx)
                            .map { it.id }
                            .filter { it.startsWith("peer_") }
                        if (stale.isNotEmpty()) {
                            ShortcutManagerCompat.removeLongLivedShortcuts(ctx, stale)
                        }
                    } catch (_: Exception) {
                    }
                }
            }
        }
        result.success(true)
    }

    private fun dispatchQuickClipboardSendInternal(
        peerId: String,
        text: String?,
        uris: List<Uri>,
        isClipboard: Boolean,
        onDispatched: (() -> Unit)?
    ) {
        val ctx = context ?: run {
            onDispatched?.invoke()
            return
        }
        if (uris.isEmpty()) {
            Handler(Looper.getMainLooper()).post {
                try {
                    channel.invokeMethod(
                        "onQuickClipboardSend",
                        mapOf(
                            "peerId" to peerId,
                            "text" to text,
                            "paths" to emptyList<String>(),
                            "fdRefs" to emptyList<ChannelDict>(),
                            "isClipboard" to isClipboard
                        )
                    )
                } catch (_: Exception) {
                } finally {
                    onDispatched?.invoke()
                }
            }
            return
        }
        pluginScope.launch(Dispatchers.IO) {
            val resolvedPaths = mutableListOf<String>()
            val fdRefs = mutableListOf<ChannelDict>()
            for (uri in uris) {
                when (val item = resolveUriZeroCopy(ctx, uri)) {
                    is ResolvedSourceItem.LocalPath -> resolvedPaths.add(item.path)
                    is ResolvedSourceItem.StagedFd -> fdRefs.add(
                        mapOf(
                            "token" to item.token,
                            "name" to item.name,
                            "size" to item.size,
                            "mtimeNs" to item.mtimeNs
                        )
                    )
                    null -> {}
                }
            }
            withContext(Dispatchers.Main) {
                try {
                    channel.invokeMethod(
                        "onQuickClipboardSend",
                        mapOf(
                            "peerId" to peerId,
                            "text" to text,
                            "paths" to resolvedPaths,
                            "fdRefs" to fdRefs,
                            "isClipboard" to isClipboard
                        )
                    )
                } catch (_: Exception) {
                } finally {
                    onDispatched?.invoke()
                }
            }
        }
    }

    private fun getPublicDownloadsDirInternal(): String {
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        return File(downloads, "PeerBolt").absolutePath
    }


    /**
     * Queries live Android Wi-Fi telemetry (RSSI dBm, frequency/band, link speed, Wi-Fi 4/5/6/6E/7
     * standard, interface name, and direct-vs-router status) without disclosing SSID or BSSID (#41d / C1).
     */
    private fun getAndroidWifiInfoInternal(): Map<String, Any?>? {
        return try {
            val ctx = context ?: return null
            val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            val wm = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            val activeNet = cm?.activeNetwork
            val caps = if (activeNet != null) cm.getNetworkCapabilities(activeNet) else null
            val linkProps = if (activeNet != null) cm.getLinkProperties(activeNet) else null
            val ifaceName = linkProps?.interfaceName

            var wifiInfo: WifiInfo? = null
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && caps != null) {
                wifiInfo = caps.transportInfo as? WifiInfo
            }
            if (wifiInfo == null && wm != null) {
                @Suppress("DEPRECATION")
                wifiInfo = wm.connectionInfo
            }

            val lowerIf = ifaceName?.lowercase() ?: ""
            val isDirectIface = lowerIf.startsWith("ap") ||
                lowerIf.startsWith("swlan") ||
                lowerIf.startsWith("softap") ||
                lowerIf.startsWith("p2p-") ||
                lowerIf.startsWith("rndis") ||
                lowerIf.startsWith("usb")

            if (wifiInfo == null && !isDirectIface) {
                return null
            }

            val rawRssi = wifiInfo?.rssi ?: -127
            val rssiDbm: Int? = if (rawRssi in -126..-1) rawRssi else null
            val rawFreq = wifiInfo?.frequency ?: -1
            val frequencyMhz: Int? = if (rawFreq in 2400..7200) rawFreq else null
            val band: String? = when {
                frequencyMhz == null -> null
                frequencyMhz < 3000 -> "2.4 GHz"
                frequencyMhz < 5925 -> "5 GHz"
                else -> "6 GHz"
            }

            val linkSpeedMbps: Int? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && wifiInfo != null) {
                val tx = wifiInfo.txLinkSpeedMbps
                val rx = wifiInfo.rxLinkSpeedMbps
                val fallback = wifiInfo.linkSpeed
                listOf(tx, rx, fallback).firstOrNull { it > 0 }
            } else {
                wifiInfo?.linkSpeed?.takeIf { it > 0 }
            }

            val wifiStandard: String? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && wifiInfo != null) {
                when (wifiInfo.wifiStandard) {
                    ScanResult.WIFI_STANDARD_11N -> "Wi-Fi 4"
                    ScanResult.WIFI_STANDARD_11AC -> "Wi-Fi 5"
                    ScanResult.WIFI_STANDARD_11AX -> if ((frequencyMhz ?: 0) >= 5925) "Wi-Fi 6E" else "Wi-Fi 6"
                    8 -> "Wi-Fi 7" // ScanResult.WIFI_STANDARD_11BE (API 33+)
                    ScanResult.WIFI_STANDARD_LEGACY -> "Legacy Wi-Fi"
                    else -> null
                }
            } else {
                null
            }

            mapOf(
                "rssiDbm" to rssiDbm,
                "frequencyMhz" to frequencyMhz,
                "band" to band,
                "linkSpeedMbps" to linkSpeedMbps,
                "wifiStandard" to wifiStandard,
                "interfaceName" to ifaceName,
                "isDirect" to isDirectIface
            )
        } catch (_: Exception) {
            null
        }
    }


    private fun findHotspotIpv4Address(): String? {
        return try {
            val ifaces = NetworkInterface.getNetworkInterfaces()?.toList() ?: return null
            val preferred = listOf("ap", "swlan", "softap", "wlan")
            for (prefix in preferred) {
                for (iface in ifaces) {
                    if (!iface.isUp || iface.isLoopback) continue
                    val name = iface.name.lowercase()
                    if (!name.startsWith(prefix)) continue
                    for (addr in iface.inetAddresses.toList()) {
                        if (addr is Inet4Address && !addr.isLoopbackAddress && !addr.isLinkLocalAddress) {
                            val host = addr.hostAddress
                            if (!host.isNullOrBlank()) return host
                        }
                    }
                }
            }
            null
        } catch (_: Exception) {
            null
        }
    }

    private fun stopLocalOnlyHotspotInternal() {
        try {
            localOnlyHotspotReservation?.close()
        } catch (_: Exception) {
        } finally {
            localOnlyHotspotReservation = null
        }
    }

    /**
     * Starts an Android `LocalOnlyHotspot` (API 26+) and reads back its real SSID, passphrase,
     * security type, band, and IPv4 address for dual `peerbolt://` + `WIFI:` QR pairing (#41d / C7-Android).
     */
    private fun startLocalOnlyHotspotInternal(result: Result) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            result.error("UNSUPPORTED", "LocalOnlyHotspot requires Android 8.0 (API 26)+", null)
            return
        }
        val ctx = context
        if (ctx == null) {
            result.error("NO_CONTEXT", "Plugin context unavailable", null)
            return
        }

        val requiredPerm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.NEARBY_WIFI_DEVICES
        } else {
            Manifest.permission.ACCESS_FINE_LOCATION
        }
        if (ContextCompat.checkSelfPermission(ctx, requiredPerm) != PackageManager.PERMISSION_GRANTED) {
            activity?.let { act ->
                ActivityCompat.requestPermissions(act, arrayOf(requiredPerm), 4107)
            }
            result.error(
                "PERMISSION_REQUIRED",
                "Grant Nearby Wi-Fi / Location permission and tap Create Direct Hotspot again.",
                null
            )
            return
        }

        val wm = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        if (wm == null) {
            result.error("UNAVAILABLE", "WifiManager unavailable", null)
            return
        }

        // Reuse existing reservation if already active
        localOnlyHotspotReservation?.let { existing ->
            result.success(buildHotspotPayload(existing))
            return
        }

        try {
            wm.startLocalOnlyHotspot(
                object : WifiManager.LocalOnlyHotspotCallback() {
                    override fun onStarted(reservation: WifiManager.LocalOnlyHotspotReservation) {
                        localOnlyHotspotReservation = reservation
                        Handler(Looper.getMainLooper()).post {
                            try {
                                result.success(buildHotspotPayload(reservation))
                            } catch (e: Exception) {
                                result.error("HOTSPOT_PAYLOAD_ERROR", e.message, null)
                            }
                        }
                    }

                    override fun onStopped() {
                        localOnlyHotspotReservation = null
                    }

                    override fun onFailed(reason: Int) {
                        localOnlyHotspotReservation = null
                        val reasonText = when (reason) {
                            ERROR_NO_CHANNEL -> "No Wi-Fi channel available (try turning off existing tethering)"
                            ERROR_GENERIC -> "Generic hotspot error"
                            ERROR_INCOMPATIBLE_MODE -> "Incompatible Wi-Fi mode (disable existing hotspot first)"
                            ERROR_TETHERING_DISALLOWED -> "Hotspot disallowed by device policy"
                            else -> "Hotspot failed (code $reason)"
                        }
                        Handler(Looper.getMainLooper()).post {
                            try {
                                result.error("HOTSPOT_FAILED", reasonText, null)
                            } catch (_: Exception) {
                            }
                        }
                    }
                },
                Handler(Looper.getMainLooper())
            )
        } catch (se: SecurityException) {
            result.error("PERMISSION_DENIED", se.message ?: "Permission denied", null)
        } catch (e: Exception) {
            result.error("HOTSPOT_ERROR", e.message ?: "Failed to start LocalOnlyHotspot", null)
        }
    }

    private fun buildHotspotPayload(reservation: WifiManager.LocalOnlyHotspotReservation): Map<String, Any?> {
        var ssid = ""
        var passphrase = ""
        var security = "wpa2"
        var band = "2.4 / 5 GHz"

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val cfg = reservation.softApConfiguration
            @Suppress("DEPRECATION")
            ssid = cfg.ssid ?: ""
            passphrase = cfg.passphrase ?: ""
            security = when (cfg.securityType) {
                SoftApConfiguration.SECURITY_TYPE_OPEN -> "open"
                SoftApConfiguration.SECURITY_TYPE_WPA3_SAE -> "wpa3"
                SoftApConfiguration.SECURITY_TYPE_WPA3_SAE_TRANSITION -> "wpa2"
                else -> "wpa2"
            }
            // SoftApConfiguration.getBand()/getBands() are @SystemApi in AOSP; probe safely with fallback.
            band = readSoftApBandLabel(cfg)
        } else {
            @Suppress("DEPRECATION")
            val cfg = reservation.wifiConfiguration
            @Suppress("DEPRECATION")
            ssid = cfg?.SSID ?: ""
            @Suppress("DEPRECATION")
            passphrase = cfg?.preSharedKey ?: ""
            security = if (passphrase.isEmpty()) "open" else "wpa2"
        }

        val ip = findHotspotIpv4Address()
        return mapOf(
            "ssid" to ssid,
            "passphrase" to passphrase,
            "security" to security,
            "band" to band,
            "ip" to ip
        )
    }


    private fun readSoftApBandLabel(cfg: SoftApConfiguration): String {
        return try {
            val mask: Int = try {
                val arr = cfg.javaClass.getMethod("getBands").invoke(cfg) as? IntArray
                arr?.fold(0) { acc, v -> acc or v } ?: 0
            } catch (_: Exception) {
                (cfg.javaClass.getMethod("getBand").invoke(cfg) as? Int) ?: 0
            }
            val has6 = (mask and 4) != 0
            val has5 = (mask and 2) != 0
            val has2 = (mask and 1) != 0
            when {
                has6 -> "6 GHz"
                has5 && has2 -> "2.4 / 5 GHz"
                has5 -> "5 GHz"
                has2 -> "2.4 GHz"
                else -> "2.4 / 5 GHz"
            }
        } catch (_: Exception) {
            "2.4 / 5 GHz"
        }
    }

}
