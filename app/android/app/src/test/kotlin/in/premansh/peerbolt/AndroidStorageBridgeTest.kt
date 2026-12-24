// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidStorageBridgeTest {
    @Test
    fun validatesMediaStoreAndSafRoots() {
        assertTrue(ScopedStorageHelper.isMediaStoreRoot(ScopedStorageHelper.DEFAULT_MEDIASTORE_ROOT))
        assertEquals(
            "Download/PeerBolt",
            ScopedStorageHelper.parseMediaStoreBaseRelativePath(ScopedStorageHelper.DEFAULT_MEDIASTORE_ROOT),
        )
        assertNull(ScopedStorageHelper.parseMediaStoreBaseRelativePath("mediastore://../etc/passwd"))
        assertTrue(ScopedStorageHelper.isSafTreeRoot("content://com.android.externalstorage.documents/tree/primary%3ADocuments"))
        assertTrue(ScopedStorageHelper.isSupportedSafAuthority("com.android.externalstorage.documents"))
        assertTrue(ScopedStorageHelper.isSupportedSafAuthority("com.android.providers.downloads.documents"))
        assertFalse(ScopedStorageHelper.isSupportedSafAuthority("com.google.android.apps.docs.storage"))
    }

    @Test
    fun splitsAndBuildsMediaStoreRelativePathsSafely() {
        val (parents, name) = ScopedStorageHelper.splitRelativePath("Vacation/Day1/photo.jpg")!!
        assertEquals(listOf("Vacation", "Day1"), parents)
        assertEquals("photo.jpg", name)
        assertEquals(
            "Download/PeerBolt/Vacation/Day1",
            ScopedStorageHelper.buildMediaStoreRelativePath("Download/PeerBolt", parents),
        )
        assertNull(ScopedStorageHelper.splitRelativePath("../escape.txt"))
        assertEquals("movie.mp4", ScopedStorageHelper.stripPartSuffix("movie.mp4.part"))
        assertEquals("movie.mp4", ScopedStorageHelper.stripPartSuffix("movie.mp4.pbpart"))
        assertEquals("movie.mp4.pbpart", ScopedStorageHelper.toPartFileName("movie.mp4"))
    }

    @Test
    fun buildsMediaStoreFolderDocumentIdsAndDetectsContentUris() {
        assertEquals(
            "primary:Download/PeerBolt",
            ScopedStorageHelper.mediaStoreFolderDocumentId(ScopedStorageHelper.DEFAULT_MEDIASTORE_ROOT),
        )
        assertEquals(
            "primary:Download/PeerBolt/Photos",
            ScopedStorageHelper.mediaStoreFolderDocumentId("mediastore://Download/PeerBolt/Photos"),
        )
        assertNull(ScopedStorageHelper.mediaStoreFolderDocumentId("mediastore://../escape"))
        assertTrue(ScopedStorageHelper.isContentUri("content://media/external/downloads/42"))
        assertFalse(ScopedStorageHelper.isContentUri("/storage/emulated/0/Download/PeerBolt/a.txt"))
    }
}
