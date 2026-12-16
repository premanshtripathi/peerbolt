// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QrDecodeHelperTest {
    private fun renderQrToPaddedYPlane(
        payload: String,
        size: Int,
        rowStridePadding: Int,
        invert: Boolean = false,
    ): ByteArray {
        val matrix = QRCodeWriter().encode(payload, BarcodeFormat.QR_CODE, size, size)
        val stride = size + rowStridePadding
        val y = ByteArray(stride * size) { 0x7F.toByte() }
        val dark: Byte = if (invert) 0xF5.toByte() else 0x0A.toByte()
        val light: Byte = if (invert) 0x0A.toByte() else 0xF5.toByte()
        for (row in 0 until size) {
            val base = row * stride
            for (col in 0 until size) {
                y[base + col] = if (matrix.get(col, row)) dark else light
            }
        }
        return y
    }

    @Test
    fun decodesPeerBoltQrFromStridePaddedYPlane() {
        val payload = "peerbolt://j?h=192.168.1.42&p=41330&k=ABCDEF123456&n=998877"
        val size = 320
        val padding = 64
        val y = renderQrToPaddedYPlane(payload, size, padding, invert = false)

        val decoded = QrDecodeHelper.decodeYPlane(
            yBytes = y,
            width = size,
            height = size,
            rowStride = size + padding,
            pixelStride = 1,
        )
        assertEquals(payload, decoded)
    }

    @Test
    fun decodesInvertedDarkModeQrCode() {
        val payload = "WIFI:T:WPA;S:PeerBoltAP;P:secret123;;"
        val size = 320
        val y = renderQrToPaddedYPlane(payload, size, rowStridePadding = 32, invert = true)

        val decoded = QrDecodeHelper.decodeYPlane(
            yBytes = y,
            width = size,
            height = size,
            rowStride = size + 32,
            pixelStride = 1,
        )
        assertEquals(payload, decoded)
    }

    @Test
    fun returnsNullOnBlankFrame() {
        val blank = ByteArray(160 * 160) { 0x80.toByte() }
        assertNull(
            QrDecodeHelper.decodeYPlane(
                yBytes = blank,
                width = 160,
                height = 160,
                rowStride = 160,
            ),
        )
    }
}
