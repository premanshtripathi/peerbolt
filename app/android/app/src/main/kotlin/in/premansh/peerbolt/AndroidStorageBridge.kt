// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.webkit.MimeTypeMap
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.StatFs
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * Pure-Kotlin URI/path validation helpers for Scoped Storage (100% JVM unit-testable).
 */
typealias ScopedFileMap = Map<String, Any>

object ScopedStorageHelper {
    const val DEFAULT_MEDIASTORE_ROOT = "mediastore://Download/PeerBolt"
    const val MEDIASTORE_PREFIX = "mediastore://"
    const val CONTENT_PREFIX = "content://"

    private val SUPPORTED_SAF_AUTHORITIES = setOf(
        "com.android.externalstorage.documents",
        "com.android.providers.downloads.documents",
    )

    fun isMediaStoreRoot(rootUri: String): Boolean = rootUri.trim().startsWith(MEDIASTORE_PREFIX)

    fun isSafTreeRoot(rootUri: String): Boolean = rootUri.trim().startsWith(CONTENT_PREFIX)

    fun isContentUri(path: String): Boolean = path.trim().startsWith(CONTENT_PREFIX)

    /**
     * Maps a `mediastore://Download/PeerBolt` virtual URI to the Android external-storage
     * DocumentsUI document ID (`primary:Download/PeerBolt`) for opening the folder directly.
     */
    fun mediaStoreFolderDocumentId(rootUri: String): String? {
        val baseRel = parseMediaStoreBaseRelativePath(rootUri) ?: return null
        return "primary:$baseRel"
    }

    /**
     * Validates that a SAF tree URI belongs to a local seekable storage provider
     * (rejecting cloud providers that cannot support positional `pwrite` random I/O).
     */
    fun isSupportedSafAuthority(authority: String?): Boolean =
        authority != null && SUPPORTED_SAF_AUTHORITIES.contains(authority.trim().lowercase())

    /**
     * Extracts the base MediaStore `RELATIVE_PATH` (e.g. `Download/PeerBolt`) from a
     * `mediastore://` root URI, rejecting traversal or empty segments.
     */
    fun parseMediaStoreBaseRelativePath(rootUri: String): String? {
        if (!isMediaStoreRoot(rootUri)) return null
        val rest = rootUri.trim().removePrefix(MEDIASTORE_PREFIX).trim('/')
        if (rest.isEmpty()) return null
        val parts = rest.split('/').filter { it.isNotEmpty() }
        if (parts.any { it == "." || it == ".." || it.contains('\\') }) return null
        return parts.joinToString("/")
    }

    /**
     * Splits a sanitized relative file path (`sub/dir/photo.jpg`) into
     * `(parentSegments, fileName)`, returning `null` if invalid.
     */
    fun splitRelativePath(relPath: String): Pair<List<String>, String>? {
        val cleaned = relPath.trim().replace('\\', '/').trim('/')
        if (cleaned.isEmpty()) return null
        val segments = cleaned.split('/').filter { it.isNotEmpty() }
        if (segments.isEmpty()) return null
        if (segments.any { it == "." || it == ".." || it.any { ch -> ch.code < 0x20 } }) {
            return null
        }
        return segments.dropLast(1) to segments.last()
    }

    /**
     * Builds the MediaStore `RELATIVE_PATH` for a file beneath `baseRelativePath` and `parentSegments`.
     */
    fun buildMediaStoreRelativePath(baseRelativePath: String, parentSegments: List<String>): String {
        val base = baseRelativePath.trim('/')
        return if (parentSegments.isEmpty()) {
            base
        } else {
            "$base/${parentSegments.joinToString("/")}"
        }
    }

    const val PARTIAL_EXTENSION = ".pbpart"

    /**
     * Builds the PeerBolt partial staging filename (`<name>.pbpart`).
     */
    fun toPartFileName(name: String): String = "$name$PARTIAL_EXTENSION"

    /**
     * Strips a trailing `.pbpart` (or legacy `.part`) suffix used by the receiver pipeline.
     */
    fun stripPartSuffix(path: String): String = when {
        path.endsWith(PARTIAL_EXTENSION) -> path.removeSuffix(PARTIAL_EXTENSION)
        path.endsWith(".part") -> path.removeSuffix(".part")
        else -> path
    }
}

/**
 * Zero-UI-hop Scoped Storage bridge invoked directly from Rust worker threads via JNI (Phase 8 Step B3).
 *
 * Supports:
 * - Default `mediastore://Download/PeerBolt` using `MediaStore.Downloads` with `IS_PENDING = 1`
 *   (zero storage permissions required on Android 10+).
 * - Custom user-selected folders via persistent SAF tree URIs (`content://.../tree/...`)
 *   with `.pbpart` staging and `DocumentsContract.renameDocument()` atomic completion.
 */
class AndroidStorageBridge private constructor(private val appContext: Context) {
    private data class ActiveSinkRecord(
        val rootUri: String,
        val relPath: String,
        val uri: Uri,
        val isMediaStore: Boolean,
        val finalDisplayName: String,
        val parentDocId: String? = null,
    )

    private data class PersistedPartial(
        val rootUri: String,
        val relPath: String,
        val uriString: String,
        val isMediaStore: Boolean,
        val finalDisplayName: String,
        val updatedAtSecs: Long,
    )

    private val activeSinks = ConcurrentHashMap<String, ActiveSinkRecord>()
    private val safDirLocks = ConcurrentHashMap<String, Any>()
    private val safDirDocIdCache = ConcurrentHashMap<String, String>()
    private val partialsLock = Any()
    private val partialsFile = File(appContext.filesDir, "scoped_partials_v1.json")

    companion object {
        private const val TAG = "PeerBoltScopedStorage"

        @Volatile
        private var instance: AndroidStorageBridge? = null

        @Volatile
        private var nativeLoaded: Boolean = false

        @JvmStatic
        private external fun nativeRegisterBridge(bridge: AndroidStorageBridge)

        fun get(context: Context): AndroidStorageBridge = register(context)

        fun register(context: Context): AndroidStorageBridge {
            val existing = instance
            if (existing != null) return existing
            return synchronized(this) {
                instance ?: AndroidStorageBridge(context.applicationContext).also { bridge ->
                    instance = bridge
                    try {
                        if (!nativeLoaded) {
                            System.loadLibrary("peerbolt_ffi")
                            nativeLoaded = true
                        }
                        nativeRegisterBridge(bridge)
                        Log.i(TAG, "Registered AndroidStorageBridge with libpeerbolt_ffi")
                    } catch (t: Throwable) {
                        Log.w(TAG, "Deferred nativeRegisterBridge: ${t.message}")
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // JNI-callable entry points (signature-locked with android_storage_bridge.rs)
    // -----------------------------------------------------------------------

    fun freeSpace(rootUri: String): Long {
        return try {
            val stat = StatFs(Environment.getExternalStorageDirectory().absolutePath)
            stat.availableBytes
        } catch (e: Exception) {
            Log.w(TAG, "freeSpace($rootUri) failed: ${e.message}")
            -1L
        }
    }

    fun totalSpace(rootUri: String): Long {
        return try {
            val stat = StatFs(Environment.getExternalStorageDirectory().absolutePath)
            stat.totalBytes
        } catch (e: Exception) {
            Log.w(TAG, "totalSpace($rootUri) failed: ${e.message}")
            -1L
        }
    }

    fun ensureDir(rootUri: String, relDir: String): Boolean {
        return try {
            if (ScopedStorageHelper.isMediaStoreRoot(rootUri)) {
                // MediaStore creates RELATIVE_PATH subdirectories implicitly on file insert.
                return ScopedStorageHelper.parseMediaStoreBaseRelativePath(rootUri) != null
            }
            if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                val treeUri = Uri.parse(rootUri)
                if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) return false
                val cleaned = relDir.trim().replace('\\', '/').trim('/')
                if (cleaned.isEmpty()) return true
                val segments = cleaned.split('/').filter { it.isNotEmpty() }
                return resolveOrCreateSafDirDocId(treeUri, segments) != null
            }
            false
        } catch (e: Exception) {
            Log.w(TAG, "ensureDir($rootUri, $relDir) failed: ${e.message}")
            false
        }
    }

    fun fileMetadata(rootUri: String, relPath: String): String? {
        return try {
            val (parents, fileName) = ScopedStorageHelper.splitRelativePath(relPath) ?: return null
            if (ScopedStorageHelper.isMediaStoreRoot(rootUri)) {
                return queryMediaStoreCompletedMetadata(rootUri, parents, fileName)
            }
            if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                return querySafCompletedMetadata(Uri.parse(rootUri), parents, fileName)
            }
            null
        } catch (e: Exception) {
            Log.w(TAG, "fileMetadata($rootUri, $relPath) failed: ${e.message}")
            null
        }
    }

    fun openExistingPartFd(rootUri: String, relPartPath: String): Int {
        return try {
            val logicalRel = ScopedStorageHelper.stripPartSuffix(relPartPath)
            val tracked = findPersistedPartial(rootUri, logicalRel)
            if (tracked != null) {
                val pfd = appContext.contentResolver.openFileDescriptor(Uri.parse(tracked.uriString), "r")
                if (pfd != null) return pfd.detachFd()
            }
            if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                val (parents, fileName) = ScopedStorageHelper.splitRelativePath(logicalRel) ?: return -1
                val treeUri = Uri.parse(rootUri)
                val parentDocId = resolveSafDirDocIdIfExists(treeUri, parents) ?: return -1
                val partDocId = findChildDocumentId(treeUri, parentDocId, ScopedStorageHelper.toPartFileName(fileName)) ?: return -1
                val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, partDocId)
                val pfd = appContext.contentResolver.openFileDescriptor(docUri, "r")
                if (pfd != null) return pfd.detachFd()
            }
            -1
        } catch (e: Exception) {
            Log.w(TAG, "openExistingPartFd($rootUri, $relPartPath) failed: ${e.message}")
            -1
        }
    }

    fun openSinkFd(rootUri: String, relPath: String, size: Long, resume: Boolean): String {
        return try {
            val (parents, fileName) = ScopedStorageHelper.splitRelativePath(relPath)
                ?: return errorJson("invalid relative path: $relPath")
            val normalizedRel = (parents + fileName).joinToString("/")

            if (ScopedStorageHelper.isMediaStoreRoot(rootUri)) {
                openMediaStoreSink(rootUri, normalizedRel, parents, fileName, resume)
            } else if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                openSafSink(rootUri, normalizedRel, parents, fileName, resume)
            } else {
                errorJson("unsupported scoped storage root: $rootUri")
            }
        } catch (e: Exception) {
            Log.e(TAG, "openSinkFd($rootUri, $relPath) failed", e)
            errorJson(e.message ?: "openSinkFd failed")
        }
    }

    fun finalizeSink(token: String, mtimeNs: Long): String? {
        val record = activeSinks.remove(token) ?: return null
        val resolver = appContext.contentResolver
        return try {
            if (record.isMediaStore) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    // Delete any pre-existing completed row ONLY after transfer + verification succeed.
                    val baseRel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(record.rootUri)
                    val parents = ScopedStorageHelper.splitRelativePath(record.relPath)?.first
                    if (baseRel != null && parents != null) {
                        val relDir = ScopedStorageHelper.buildMediaStoreRelativePath(baseRel, parents)
                        val relDirSlash = if (relDir.endsWith("/")) relDir else "$relDir/"
                        val selfId = try { ContentUris.parseId(record.uri) } catch (_: Exception) { -1L }
                        val sel = if (selfId >= 0L) {
                            "${MediaStore.Downloads.DISPLAY_NAME} = ? AND (${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} = ?) AND ${MediaStore.Downloads.IS_PENDING} = 0 AND ${MediaStore.Downloads._ID} != ?"
                        } else {
                            "${MediaStore.Downloads.DISPLAY_NAME} = ? AND (${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} = ?) AND ${MediaStore.Downloads.IS_PENDING} = 0"
                        }
                        val args = if (selfId >= 0L) {
                            arrayOf(record.finalDisplayName, relDirSlash, relDir, selfId.toString())
                        } else {
                            arrayOf(record.finalDisplayName, relDirSlash, relDir)
                        }
                        try {
                            resolver.delete(MediaStore.Downloads.EXTERNAL_CONTENT_URI, sel, args)
                        } catch (e: Exception) {
                            Log.w(TAG, "MediaStore finalize overwrite delete for $relDir/${record.finalDisplayName} failed: ${e.message}")
                        }
                    }

                    val dot = record.finalDisplayName.lastIndexOf('.')
                    val extNoDot = if (dot >= 0 && dot < record.finalDisplayName.length - 1) {
                        record.finalDisplayName.substring(dot + 1).lowercase()
                    } else {
                        ""
                    }
                    val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extNoDot)
                        ?: "application/octet-stream"
                    val values = ContentValues().apply {
                        put(MediaStore.Downloads.DISPLAY_NAME, record.finalDisplayName)
                        put(MediaStore.Downloads.MIME_TYPE, mime)
                        put(MediaStore.Downloads.IS_PENDING, 0)
                    }
                    val updated = resolver.update(record.uri, values, null, null)
                    if (updated <= 0) {
                        Log.e(TAG, "MediaStore finalize update affected $updated rows for ${record.uri}")
                        return null
                    }
                }
                removePersistedPartial(record.rootUri, record.relPath)
                record.uri.toString()
            } else {
                val treeUri = Uri.parse(record.rootUri)
                // Remove any existing target file ONLY after .pbpart transfer + verification succeed.
                val selfDocId = try { DocumentsContract.getDocumentId(record.uri) } catch (_: Exception) { null }
                if (record.parentDocId != null) {
                    val existingDocId = findChildDocumentId(treeUri, record.parentDocId, record.finalDisplayName)
                    if (existingDocId != null && existingDocId != selfDocId) {
                        val existingUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, existingDocId)
                        try {
                            DocumentsContract.deleteDocument(resolver, existingUri)
                        } catch (e: Exception) {
                            Log.w(TAG, "SAF finalize overwrite delete for ${record.finalDisplayName} failed: ${e.message}")
                        }
                    }
                }
                val renamed = DocumentsContract.renameDocument(resolver, record.uri, record.finalDisplayName)
                    ?: record.uri
                removePersistedPartial(record.rootUri, record.relPath)
                renamed.toString()
            }
        } catch (e: Exception) {
            Log.e(TAG, "finalizeSink($token) failed", e)
            null
        }
    }

    fun abortSink(token: String, keepPartial: Boolean): Boolean {
        val record = activeSinks.remove(token) ?: return true
        if (keepPartial) {
            return true
        }
        removePersistedPartial(record.rootUri, record.relPath)
        val resolver = appContext.contentResolver
        return try {
            if (record.isMediaStore) {
                resolver.delete(record.uri, null, null) >= 0
            } else {
                DocumentsContract.deleteDocument(resolver, record.uri)
            }
        } catch (e: Exception) {
            Log.w(TAG, "abortSink($token) cleanup warning: ${e.message}")
            false
        }
    }

    fun listPartialsJson(rootUri: String): String {
        val arr = JSONArray()
        val tracked = readAllPersistedPartials().filter { it.rootUri == rootUri }
        val stale = mutableListOf<PersistedPartial>()

        for (item in tracked) {
            val size = queryUriSizeOrNull(Uri.parse(item.uriString))
            if (size == null) {
                stale.add(item)
                continue
            }
            val obj = JSONObject()
            obj.put("file_name", ScopedStorageHelper.toPartFileName(item.relPath))
            obj.put("bytes_on_disk", size)
            obj.put("modified_unix_secs", item.updatedAtSecs)
            arr.put(obj)
        }
        if (stale.isNotEmpty()) {
            for (s in stale) {
                removePersistedPartial(s.rootUri, s.relPath)
            }
        }
        return arr.toString()
    }

    fun deletePartial(rootUri: String, partName: String): Boolean {
        val logicalRel = ScopedStorageHelper.stripPartSuffix(partName).trim('/')
        for ((tok, rec) in activeSinks.entries) {
            if (rec.rootUri == rootUri && rec.relPath == logicalRel) {
                activeSinks.remove(tok)
            }
        }
        val tracked = findPersistedPartial(rootUri, logicalRel) ?: return true
        removePersistedPartial(rootUri, logicalRel)
        val resolver = appContext.contentResolver
        val uri = Uri.parse(tracked.uriString)
        return try {
            if (tracked.isMediaStore) {
                resolver.delete(uri, null, null) >= 0
            } else {
                DocumentsContract.deleteDocument(resolver, uri)
            }
        } catch (e: Exception) {
            Log.w(TAG, "deletePartial($partName) warning: ${e.message}")
            true
        }
    }

    // -----------------------------------------------------------------------
    // Post-receive UX helpers (open file, list received files, delete, save clip)
    // -----------------------------------------------------------------------

    fun resolveCompletedUri(rootUri: String, relativePath: String): Uri? {
        return try {
            val (parents, fileName) = ScopedStorageHelper.splitRelativePath(relativePath) ?: return null
            if (ScopedStorageHelper.isMediaStoreRoot(rootUri)) {
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
                val baseRel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(rootUri) ?: return null
                val relDir = ScopedStorageHelper.buildMediaStoreRelativePath(baseRel, parents)
                val relDirSlash = if (relDir.endsWith("/")) relDir else "$relDir/"
                val selection =
                    "${MediaStore.Downloads.DISPLAY_NAME} = ? AND (${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} = ?) AND ${MediaStore.Downloads.IS_PENDING} = 0"
                val args = arrayOf(fileName, relDirSlash, relDir)
                appContext.contentResolver.query(
                    MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                    arrayOf(MediaStore.Downloads._ID),
                    selection,
                    args,
                    "${MediaStore.Downloads.DATE_MODIFIED} DESC",
                )?.use { c ->
                    if (c.moveToFirst()) {
                        return ContentUris.withAppendedId(
                            MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                            c.getLong(0),
                        )
                    }
                }
                return null
            }
            if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                val treeUri = Uri.parse(rootUri)
                if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) return null
                val parentDocId = resolveSafDirDocIdIfExists(treeUri, parents) ?: return null
                val childDocId = findChildDocumentId(treeUri, parentDocId, fileName) ?: return null
                return DocumentsContract.buildDocumentUriUsingTree(treeUri, childDocId)
            }
            null
        } catch (e: Exception) {
            Log.w(TAG, "resolveCompletedUri($rootUri, $relativePath) failed: ${e.message}")
            null
        }
    }

    fun listReceivedFiles(rootUri: String): List<ScopedFileMap> {
        return try {
            if (ScopedStorageHelper.isMediaStoreRoot(rootUri)) {
                listMediaStoreReceivedFiles(rootUri)
            } else if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                listSafReceivedFiles(Uri.parse(rootUri))
            } else {
                emptyList()
            }
        } catch (e: Exception) {
            Log.w(TAG, "listReceivedFiles($rootUri) failed: ${e.message}")
            emptyList()
        }
    }

    private fun listMediaStoreReceivedFiles(rootUri: String): List<ScopedFileMap> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return emptyList()
        val baseRel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(rootUri) ?: return emptyList()
        val baseSlash = "$baseRel/"
        val projection = arrayOf(
            MediaStore.Downloads._ID,
            MediaStore.Downloads.DISPLAY_NAME,
            MediaStore.Downloads.RELATIVE_PATH,
            MediaStore.Downloads.SIZE,
            MediaStore.Downloads.DATE_MODIFIED,
        )
        val selection =
            "${MediaStore.Downloads.IS_PENDING} = 0 AND (${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} LIKE ?)"
        val args = arrayOf(baseSlash, baseRel, "$baseSlash%")

        val items = mutableListOf<ScopedFileMap>()
        val topFolders = mutableMapOf<String, Long>()

        appContext.contentResolver.query(
            MediaStore.Downloads.EXTERNAL_CONTENT_URI,
            projection,
            selection,
            args,
            "${MediaStore.Downloads.DATE_MODIFIED} DESC",
        )?.use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                val name = c.getString(1) ?: continue
                if (name.endsWith(".part") || name.endsWith(".pbpart") || name == ".peerbolt.journal") {
                    continue
                }
                val relPath = (c.getString(2) ?: "").trim('/')
                val size = c.getLong(3).coerceAtLeast(0L)
                val modifiedMs = (c.getLong(4).coerceAtLeast(0L)) * 1000L

                if (relPath == baseRel) {
                    val uri = ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, id)
                    items.add(
                        mapOf(
                            "name" to name,
                            "path" to uri.toString(),
                            "isDir" to false,
                            "sizeBytes" to size,
                            "modifiedMs" to modifiedMs,
                        ),
                    )
                } else if (relPath.startsWith(baseSlash)) {
                    val sub = relPath.removePrefix(baseSlash)
                    val topFolder = sub.substringBefore('/')
                    if (topFolder.isNotEmpty()) {
                        val prev = topFolders[topFolder] ?: 0L
                        if (modifiedMs > prev) topFolders[topFolder] = modifiedMs
                    }
                }
            }
        }

        for ((folderName, modifiedMs) in topFolders) {
            items.add(
                mapOf(
                    "name" to folderName,
                    "path" to "${rootUri.trimEnd('/')}/$folderName",
                    "isDir" to true,
                    "sizeBytes" to 0L,
                    "modifiedMs" to modifiedMs,
                ),
            )
        }
        return items.sortedByDescending { (it["modifiedMs"] as? Long) ?: 0L }
    }

    private fun listSafReceivedFiles(treeUri: Uri): List<ScopedFileMap> {
        if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) return emptyList()
        val rootDocId = DocumentsContract.getTreeDocumentId(treeUri)
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, rootDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED,
        )
        val items = mutableListOf<ScopedFileMap>()
        appContext.contentResolver.query(childrenUri, projection, null, null, null)?.use { c ->
            while (c.moveToNext()) {
                val docId = c.getString(0) ?: continue
                val name = c.getString(1) ?: continue
                if (name.endsWith(".part") || name.endsWith(".pbpart") || name == ".peerbolt.journal") {
                    continue
                }
                val mime = c.getString(2) ?: ""
                val isDir = mime == DocumentsContract.Document.MIME_TYPE_DIR
                val size = if (isDir) 0L else c.getLong(3).coerceAtLeast(0L)
                val modifiedMs = c.getLong(4).coerceAtLeast(0L)
                val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
                items.add(
                    mapOf(
                        "name" to name,
                        "path" to docUri.toString(),
                        "isDir" to isDir,
                        "sizeBytes" to size,
                        "modifiedMs" to modifiedMs,
                    ),
                )
            }
        }
        return items.sortedByDescending { (it["modifiedMs"] as? Long) ?: 0L }
    }

    fun deleteScopedEntry(uriOrScopedPath: String): Boolean {
        return try {
            val trimmed = uriOrScopedPath.trim()
            if (ScopedStorageHelper.isMediaStoreRoot(trimmed)) {
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
                val rel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(trimmed) ?: return false
                val relSlash = "$rel/"
                val selection =
                    "${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} LIKE ?"
                val args = arrayOf(relSlash, rel, "$relSlash%")
                appContext.contentResolver.delete(
                    MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                    selection,
                    args,
                ) >= 0
            } else if (ScopedStorageHelper.isContentUri(trimmed)) {
                val uri = Uri.parse(trimmed)
                if (uri.authority == MediaStore.AUTHORITY) {
                    appContext.contentResolver.delete(uri, null, null) > 0
                } else {
                    DocumentsContract.deleteDocument(appContext.contentResolver, uri)
                }
            } else {
                false
            }
        } catch (e: Exception) {
            Log.w(TAG, "deleteScopedEntry($uriOrScopedPath) failed: ${e.message}")
            false
        }
    }

    fun saveStagedFile(sourcePath: String, rootUri: String, preferredFileName: String?): String? {
        return try {
            val srcFile = File(sourcePath)
            if (!srcFile.exists() || !srcFile.isFile) return null
            val rawName = (preferredFileName?.takeIf { it.isNotBlank() } ?: srcFile.name)
                .replace('/', '_')
                .replace('\\', '_')
                .trim()
                .ifEmpty { "clipboard_item" }

            val dot = rawName.lastIndexOf('.')
            val stem = if (dot > 0) rawName.substring(0, dot) else rawName
            val ext = if (dot > 0) rawName.substring(dot) else ""
            var finalName = rawName
            var suffix = 1
            while (fileMetadata(rootUri, finalName) != null && suffix <= 500) {
                finalName = "$stem ($suffix)$ext"
                suffix++
            }

            val extNoDot = ext.removePrefix(".").lowercase()
            val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extNoDot)
                ?: "application/octet-stream"
            val resolver = appContext.contentResolver

            if (ScopedStorageHelper.isMediaStoreRoot(rootUri)) {
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
                val baseRel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(rootUri) ?: return null
                val values = ContentValues().apply {
                    put(MediaStore.Downloads.DISPLAY_NAME, finalName)
                    put(MediaStore.Downloads.RELATIVE_PATH, baseRel)
                    put(MediaStore.Downloads.MIME_TYPE, mime)
                    put(MediaStore.Downloads.IS_PENDING, 1)
                }
                val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return null
                try {
                    resolver.openOutputStream(uri)?.use { out ->
                        srcFile.inputStream().use { inp -> inp.copyTo(out, 256 * 1024) }
                    } ?: run {
                        resolver.delete(uri, null, null)
                        return null
                    }
                    val done = ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }
                    resolver.update(uri, done, null, null)
                    return uri.toString()
                } catch (e: Exception) {
                    try {
                        resolver.delete(uri, null, null)
                    } catch (_: Exception) {
                    }
                    throw e
                }
            } else if (ScopedStorageHelper.isSafTreeRoot(rootUri)) {
                val treeUri = Uri.parse(rootUri)
                if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) return null
                val rootDocId = DocumentsContract.getTreeDocumentId(treeUri)
                val parentUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, rootDocId)
                val docUri = DocumentsContract.createDocument(resolver, parentUri, mime, finalName)
                    ?: return null
                try {
                    resolver.openOutputStream(docUri)?.use { out ->
                        srcFile.inputStream().use { inp -> inp.copyTo(out, 256 * 1024) }
                    } ?: run {
                        DocumentsContract.deleteDocument(resolver, docUri)
                        return null
                    }
                    return docUri.toString()
                } catch (e: Exception) {
                    try {
                        DocumentsContract.deleteDocument(resolver, docUri)
                    } catch (_: Exception) {
                    }
                    throw e
                }
            }
            null
        } catch (e: Exception) {
            Log.e(TAG, "saveStagedFile($sourcePath -> $rootUri) failed", e)
            null
        }
    }

    // -----------------------------------------------------------------------
    // MediaStore.Downloads implementation (Android 10+ / API 29+, zero perms)
    // -----------------------------------------------------------------------

    private fun openMediaStoreSink(
        rootUri: String,
        normalizedRel: String,
        parents: List<String>,
        fileName: String,
        resume: Boolean,
    ): String {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return errorJson("MediaStore.Downloads requires Android 10 (API 29) or higher")
        }
        val baseRel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(rootUri)
            ?: return errorJson("invalid MediaStore root: $rootUri")
        val relativePath = ScopedStorageHelper.buildMediaStoreRelativePath(baseRel, parents)
        val resolver = appContext.contentResolver

        var uri: Uri? = null
        if (resume) {
            val tracked = findPersistedPartial(rootUri, normalizedRel)
            if (tracked != null) {
                val candidate = Uri.parse(tracked.uriString)
                if (queryUriSizeOrNull(candidate) != null) {
                    uri = candidate
                }
            }
        }

        if (uri == null) {
            // If overwriting a previously owned completed file with identical RELATIVE_PATH + DISPLAY_NAME,
            // clean up any prior stale pending entry we tracked for this path.
            findPersistedPartial(rootUri, normalizedRel)?.let { stale ->
                try {
                    resolver.delete(Uri.parse(stale.uriString), null, null)
                } catch (_: Exception) {
                }
                removePersistedPartial(rootUri, normalizedRel)
            }

            // Stage pending writes as `<fileName>.pbpart` with IS_PENDING = 1 so existing completed
            // files stay untouched until finalizeSink() runs after full verification.
            val partDisplayName = ScopedStorageHelper.toPartFileName(fileName)
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, partDisplayName)
                put(MediaStore.Downloads.RELATIVE_PATH, relativePath)
                put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: return errorJson("MediaStore.insert returned null for $relativePath/$fileName")
        }

        val mode = if (resume) "rw" else "rwt"
        val pfd = try {
            resolver.openFileDescriptor(uri, mode)
        } catch (_: Exception) {
            resolver.openFileDescriptor(uri, "rw")
        } ?: return errorJson("openFileDescriptor returned null for $uri")

        val rawFd = pfd.detachFd()
        val token = UUID.randomUUID().toString()
        activeSinks[token] = ActiveSinkRecord(
            rootUri = rootUri,
            relPath = normalizedRel,
            uri = uri,
            isMediaStore = true,
            finalDisplayName = fileName,
        )
        upsertPersistedPartial(
            PersistedPartial(
                rootUri = rootUri,
                relPath = normalizedRel,
                uriString = uri.toString(),
                isMediaStore = true,
                finalDisplayName = fileName,
                updatedAtSecs = System.currentTimeMillis() / 1000L,
            ),
        )
        return JSONObject().apply {
            put("fd", rawFd)
            put("token", token)
        }.toString()
    }

    private fun queryMediaStoreCompletedMetadata(
        rootUri: String,
        parents: List<String>,
        fileName: String,
    ): String? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
        val baseRel = ScopedStorageHelper.parseMediaStoreBaseRelativePath(rootUri) ?: return null
        val relDir = ScopedStorageHelper.buildMediaStoreRelativePath(baseRel, parents)
        val relDirSlash = if (relDir.endsWith("/")) relDir else "$relDir/"

        val projection = arrayOf(
            MediaStore.Downloads.SIZE,
            MediaStore.Downloads.DATE_MODIFIED,
        )
        val selection =
            "${MediaStore.Downloads.DISPLAY_NAME} = ? AND (${MediaStore.Downloads.RELATIVE_PATH} = ? OR ${MediaStore.Downloads.RELATIVE_PATH} = ?) AND ${MediaStore.Downloads.IS_PENDING} = 0"
        val selectionArgs = arrayOf(fileName, relDirSlash, relDir)

        appContext.contentResolver.query(
            MediaStore.Downloads.EXTERNAL_CONTENT_URI,
            projection,
            selection,
            selectionArgs,
            null,
        )?.use { cursor ->
            if (cursor.moveToFirst()) {
                val size = cursor.getLong(0).coerceAtLeast(0L)
                val modifiedSecs = cursor.getLong(1)
                return JSONObject().apply {
                    put("is_file", true)
                    put("len", size)
                    if (modifiedSecs > 0) put("mtime_ms", modifiedSecs * 1000L)
                }.toString()
            }
        }
        return null
    }

    // -----------------------------------------------------------------------
    // Custom SAF Tree implementation (content://.../tree/...)
    // -----------------------------------------------------------------------

    private fun openSafSink(
        rootUri: String,
        normalizedRel: String,
        parents: List<String>,
        fileName: String,
        resume: Boolean,
    ): String {
        val treeUri = Uri.parse(rootUri)
        if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) {
            return errorJson("unsupported non-local SAF provider: ${treeUri.authority}")
        }
        val parentDocId = resolveOrCreateSafDirDocId(treeUri, parents)
            ?: return errorJson("could not create SAF parent directories for $normalizedRel")
        val partName = ScopedStorageHelper.toPartFileName(fileName)
        val resolver = appContext.contentResolver

        var docUri: Uri? = null
        val existingPartId = findChildDocumentId(treeUri, parentDocId, partName)
        if (existingPartId != null) {
            val candidate = DocumentsContract.buildDocumentUriUsingTree(treeUri, existingPartId)
            if (resume) {
                docUri = candidate
            } else {
                try {
                    DocumentsContract.deleteDocument(resolver, candidate)
                } catch (_: Exception) {
                }
            }
        }

        if (docUri == null) {
            // Do NOT delete any existing completed SAF document here — finalizeSink() replaces it
            // only after the `.pbpart` transfer completes and passes verification.
            val parentUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, parentDocId)
            docUri = DocumentsContract.createDocument(
                resolver,
                parentUri,
                "application/octet-stream",
                partName,
            ) ?: return errorJson("DocumentsContract.createDocument returned null for $partName")
        }

        val mode = if (resume) "rw" else "rwt"
        val pfd = try {
            resolver.openFileDescriptor(docUri, mode)
        } catch (_: Exception) {
            resolver.openFileDescriptor(docUri, "rw")
        } ?: return errorJson("openFileDescriptor returned null for SAF $docUri")

        val rawFd = pfd.detachFd()
        val token = UUID.randomUUID().toString()
        activeSinks[token] = ActiveSinkRecord(
            rootUri = rootUri,
            relPath = normalizedRel,
            uri = docUri,
            isMediaStore = false,
            finalDisplayName = fileName,
            parentDocId = parentDocId,
        )
        upsertPersistedPartial(
            PersistedPartial(
                rootUri = rootUri,
                relPath = normalizedRel,
                uriString = docUri.toString(),
                isMediaStore = false,
                finalDisplayName = fileName,
                updatedAtSecs = System.currentTimeMillis() / 1000L,
            ),
        )
        return JSONObject().apply {
            put("fd", rawFd)
            put("token", token)
        }.toString()
    }

    private fun querySafCompletedMetadata(
        treeUri: Uri,
        parents: List<String>,
        fileName: String,
    ): String? {
        if (!ScopedStorageHelper.isSupportedSafAuthority(treeUri.authority)) return null
        val parentDocId = resolveSafDirDocIdIfExists(treeUri, parents) ?: return null
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED,
        )
        appContext.contentResolver.query(childrenUri, projection, null, null, null)?.use { c ->
            while (c.moveToNext()) {
                val name = c.getString(0) ?: continue
                if (name.equals(fileName, ignoreCase = true)) {
                    val mime = c.getString(1) ?: ""
                    val isDir = mime == DocumentsContract.Document.MIME_TYPE_DIR
                    val size = c.getLong(2).coerceAtLeast(0L)
                    val mtimeMs = c.getLong(3)
                    return JSONObject().apply {
                        put("is_file", !isDir)
                        put("len", size)
                        if (mtimeMs > 0) put("mtime_ms", mtimeMs)
                    }.toString()
                }
            }
        }
        return null
    }

    private fun resolveOrCreateSafDirDocId(treeUri: Uri, segments: List<String>): String? {
        val rootKey = treeUri.toString()
        val rootDocId = DocumentsContract.getTreeDocumentId(treeUri)
        if (segments.isEmpty()) return rootDocId

        val fullCacheKey = "$rootKey::${segments.joinToString("/")}"
        safDirDocIdCache[fullCacheKey]?.let { return it }

        val lock = safDirLocks.computeIfAbsent(rootKey) { Any() }
        synchronized(lock) {
            safDirDocIdCache[fullCacheKey]?.let { return it }
            var currentDocId = rootDocId
            val prefix = mutableListOf<String>()
            val resolver = appContext.contentResolver

            for (seg in segments) {
                prefix.add(seg)
                val stepKey = "$rootKey::${prefix.joinToString("/")}"
                val cached = safDirDocIdCache[stepKey]
                if (cached != null) {
                    currentDocId = cached
                    continue
                }
                val existing = findChildDocumentId(
                    treeUri,
                    currentDocId,
                    seg,
                    requireDir = true,
                )
                currentDocId = if (existing != null) {
                    existing
                } else {
                    val parentUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, currentDocId)
                    val created = DocumentsContract.createDocument(
                        resolver,
                        parentUri,
                        DocumentsContract.Document.MIME_TYPE_DIR,
                        seg,
                    ) ?: return null
                    DocumentsContract.getDocumentId(created)
                }
                safDirDocIdCache[stepKey] = currentDocId
            }
            return currentDocId
        }
    }

    private fun resolveSafDirDocIdIfExists(treeUri: Uri, segments: List<String>): String? {
        val rootKey = treeUri.toString()
        var currentDocId = DocumentsContract.getTreeDocumentId(treeUri)
        if (segments.isEmpty()) return currentDocId

        val fullCacheKey = "$rootKey::${segments.joinToString("/")}"
        safDirDocIdCache[fullCacheKey]?.let { return it }

        for (seg in segments) {
            currentDocId = findChildDocumentId(treeUri, currentDocId, seg, requireDir = true)
                ?: return null
        }
        safDirDocIdCache[fullCacheKey] = currentDocId
        return currentDocId
    }

    private fun findChildDocumentId(
        treeUri: Uri,
        parentDocId: String,
        displayName: String,
        requireDir: Boolean = false,
    ): String? {
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )
        appContext.contentResolver.query(childrenUri, projection, null, null, null)?.use { c ->
            while (c.moveToNext()) {
                val id = c.getString(0) ?: continue
                val name = c.getString(1) ?: continue
                val mime = c.getString(2) ?: ""
                if (name.equals(displayName, ignoreCase = true)) {
                    if (requireDir && mime != DocumentsContract.Document.MIME_TYPE_DIR) continue
                    return id
                }
            }
        }
        return null
    }

    // -----------------------------------------------------------------------
    // Lightweight app-private partial transfer tracker
    // -----------------------------------------------------------------------

    private fun queryUriSizeOrNull(uri: Uri): Long? {
        return try {
            appContext.contentResolver.openAssetFileDescriptor(uri, "r")?.use { afd ->
                afd.length.coerceAtLeast(0L)
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun readAllPersistedPartials(): List<PersistedPartial> {
        synchronized(partialsLock) {
            if (!partialsFile.exists()) return emptyList()
            return try {
                val arr = JSONArray(partialsFile.readText())
                buildList {
                    for (i in 0 until arr.length()) {
                        val o = arr.getJSONObject(i)
                        add(
                            PersistedPartial(
                                rootUri = o.getString("rootUri"),
                                relPath = o.getString("relPath"),
                                uriString = o.getString("uriString"),
                                isMediaStore = o.getBoolean("isMediaStore"),
                                finalDisplayName = o.getString("finalDisplayName"),
                                updatedAtSecs = o.optLong("updatedAtSecs", 0L),
                            ),
                        )
                    }
                }
            } catch (_: Exception) {
                emptyList()
            }
        }
    }

    private fun writeAllPersistedPartials(list: List<PersistedPartial>) {
        val arr = JSONArray()
        for (p in list) {
            arr.put(
                JSONObject().apply {
                    put("rootUri", p.rootUri)
                    put("relPath", p.relPath)
                    put("uriString", p.uriString)
                    put("isMediaStore", p.isMediaStore)
                    put("finalDisplayName", p.finalDisplayName)
                    put("updatedAtSecs", p.updatedAtSecs)
                },
            )
        }
        val tmp = File(partialsFile.parentFile, "${partialsFile.name}.tmp")
        tmp.writeText(arr.toString())
        if (!tmp.renameTo(partialsFile)) {
            partialsFile.writeText(arr.toString())
            tmp.delete()
        }
    }

    private fun findPersistedPartial(rootUri: String, relPath: String): PersistedPartial? =
        readAllPersistedPartials().firstOrNull { it.rootUri == rootUri && it.relPath == relPath }

    private fun upsertPersistedPartial(entry: PersistedPartial) {
        synchronized(partialsLock) {
            val filtered = readAllPersistedPartials()
                .filterNot { it.rootUri == entry.rootUri && it.relPath == entry.relPath }
            writeAllPersistedPartials(filtered + entry)
        }
    }

    private fun removePersistedPartial(rootUri: String, relPath: String) {
        synchronized(partialsLock) {
            val existing = readAllPersistedPartials()
            val filtered = existing.filterNot { it.rootUri == rootUri && it.relPath == relPath }
            if (filtered.size != existing.size) {
                writeAllPersistedPartials(filtered)
            }
        }
    }

    private fun errorJson(msg: String): String = JSONObject().put("err", msg).toString()
}
