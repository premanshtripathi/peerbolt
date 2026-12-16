// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

package `in`.premansh.peerbolt

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.util.Size
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.enableEdgeToEdge
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.EnumMap
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Pure-FOSS Y-plane QR decoder backed by ZXing Core (Apache-2.0, zero external deps).
 * Extracted as an object so JVM unit tests can exercise real stride-padded YUV frames.
 */
object QrDecodeHelper {
    private val decodeHints: Map<DecodeHintType, Any> = EnumMap<DecodeHintType, Any>(
        DecodeHintType::class.java
    ).apply {
        put(DecodeHintType.POSSIBLE_FORMATS, listOf(BarcodeFormat.QR_CODE))
        put(DecodeHintType.CHARACTER_SET, "UTF-8")
        put(DecodeHintType.ALSO_INVERTED, true)
    }

    /**
     * Copies a camera Y-plane (handling rowStride padding and pixelStride) into a tight
     * width*height byte array and decodes any QR code present.
     */
    fun decodeYPlane(
        yBytes: ByteArray,
        width: Int,
        height: Int,
        rowStride: Int,
        pixelStride: Int = 1,
        reader: QRCodeReader = QRCodeReader(),
    ): String? {
        if (width <= 0 || height <= 0 || rowStride < width) return null
        val tight: ByteArray = if (rowStride == width && pixelStride == 1 && yBytes.size >= width * height) {
            yBytes
        } else {
            val out = ByteArray(width * height)
            var dst = 0
            for (row in 0 until height) {
                val rowStart = row * rowStride
                if (rowStart >= yBytes.size) break
                if (pixelStride == 1) {
                    val copyLen = minOf(width, yBytes.size - rowStart)
                    System.arraycopy(yBytes, rowStart, out, dst, copyLen)
                } else {
                    for (col in 0 until width) {
                        val idx = rowStart + col * pixelStride
                        if (idx >= yBytes.size) break
                        out[dst + col] = yBytes[idx]
                    }
                }
                dst += width
            }
            out
        }

        val source = PlanarYUVLuminanceSource(
            tight,
            width,
            height,
            0,
            0,
            width,
            height,
            false,
        )

        // Pass 1: HybridBinarizer (best for uneven lighting & printed QRs)
        try {
            reader.reset()
            val text = reader.decode(BinaryBitmap(HybridBinarizer(source)), decodeHints)?.text?.trim()
            if (!text.isNullOrEmpty()) return text
        } catch (_: ReaderException) {
            // Fall through to GlobalHistogramBinarizer
        }

        // Pass 2: GlobalHistogramBinarizer (handles glossy monitors & low-contrast displays)
        try {
            reader.reset()
            val text = reader.decode(BinaryBitmap(GlobalHistogramBinarizer(source)), decodeHints)?.text?.trim()
            if (!text.isNullOrEmpty()) return text
        } catch (_: ReaderException) {
            // Fall through to inverted pass
        }

        // Pass 3: Explicit luminance inversion for dark-mode / white-on-black QR codes
        try {
            reader.reset()
            val text = reader.decode(BinaryBitmap(HybridBinarizer(source.invert())), decodeHints)?.text?.trim()
            if (!text.isNullOrEmpty()) return text
        } catch (_: ReaderException) {
            // No QR detected in this frame
        }

        return null
    }
}

/**
 * Native pure-FOSS QR scanner Activity (Jetpack CameraX + ZXing Core).
 *
 * Designed for Android 16 (API 36) edge-to-edge and resizable large-screen displays
 * with zero proprietary Google ML Kit or Play Services dependencies.
 */
class QrScannerActivity : ComponentActivity() {
    companion object {
        const val EXTRA_QR_RESULT = "qr_result"
        const val EXTRA_TITLE = "title"
        const val EXTRA_HINT = "hint"
    }

    private lateinit var previewView: PreviewView
    private lateinit var torchButton: ImageButton
    private lateinit var switchCameraButton: ImageButton
    private lateinit var statusText: TextView

    private lateinit var analysisExecutor: ExecutorService
    private val qrReader = QRCodeReader()
    private val handled = AtomicBoolean(false)

    private var cameraProvider: ProcessCameraProvider? = null
    private var activeCamera: Camera? = null
    private var lensFacing: Int = CameraSelector.LENS_FACING_BACK
    private var torchEnabled: Boolean = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA)
            != PackageManager.PERMISSION_GRANTED
        ) {
            setResult(Activity.RESULT_CANCELED)
            finish()
            return
        }

        analysisExecutor = Executors.newSingleThreadExecutor()
        buildLayout()
        startCameraProvider()
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    private fun buildLayout() {
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
        }

        previewView = PreviewView(this).apply {
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
        root.addView(
            previewView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            ),
        )

        // Centered viewfinder guide
        val reticle = View(this).apply {
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                cornerRadius = dp(18).toFloat()
                setColor(Color.TRANSPARENT)
                setStroke(dp(3), Color.argb(210, 255, 255, 255))
            }
        }
        val reticleSize = dp(248)
        root.addView(
            reticle,
            FrameLayout.LayoutParams(reticleSize, reticleSize, Gravity.CENTER),
        )

        // Top action bar
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.argb(150, 0, 0, 0))
            setPadding(dp(8), dp(12), dp(8), dp(12))
        }

        val closeBtn = ImageButton(this).apply {
            setImageResource(android.R.drawable.ic_menu_close_clear_cancel)
            setColorFilter(Color.WHITE)
            setBackgroundColor(Color.TRANSPARENT)
            contentDescription = "Close"
            setPadding(dp(12), dp(12), dp(12), dp(12))
            setOnClickListener {
                setResult(Activity.RESULT_CANCELED)
                finish()
            }
        }

        val titleView = TextView(this).apply {
            text = intent.getStringExtra(EXTRA_TITLE)?.takeIf { it.isNotBlank() } ?: "Scan QR Code"
            setTextColor(Color.WHITE)
            textSize = 18f
            setPadding(dp(8), 0, dp(8), 0)
        }

        torchButton = ImageButton(this).apply {
            setImageResource(android.R.drawable.ic_menu_compass)
            setColorFilter(Color.WHITE)
            setBackgroundColor(Color.TRANSPARENT)
            contentDescription = "Toggle Flashlight"
            setPadding(dp(12), dp(12), dp(12), dp(12))
            visibility = View.GONE
            setOnClickListener { toggleTorch() }
        }

        switchCameraButton = ImageButton(this).apply {
            setImageResource(android.R.drawable.ic_menu_rotate)
            setColorFilter(Color.WHITE)
            setBackgroundColor(Color.TRANSPARENT)
            contentDescription = "Switch Camera"
            setPadding(dp(12), dp(12), dp(12), dp(12))
            visibility = View.GONE
            setOnClickListener { switchCamera() }
        }

        topBar.addView(closeBtn)
        topBar.addView(
            titleView,
            LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f),
        )
        topBar.addView(torchButton)
        topBar.addView(switchCameraButton)

        root.addView(
            topBar,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP,
            ),
        )

        // Bottom hint banner
        statusText = TextView(this).apply {
            text = intent.getStringExtra(EXTRA_HINT)?.takeIf { it.isNotBlank() }
                ?: "Point camera at a PeerBolt or Wi-Fi QR code"
            setTextColor(Color.WHITE)
            textSize = 14f
            gravity = Gravity.CENTER
            setBackgroundColor(Color.argb(165, 0, 0, 0))
            setPadding(dp(16), dp(14), dp(16), dp(14))
        }
        root.addView(
            statusText,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM,
            ),
        )

        // Android 16 edge-to-edge inset safety
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val sysBars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            topBar.setPadding(
                dp(8) + sysBars.left,
                dp(12) + sysBars.top,
                dp(8) + sysBars.right,
                dp(12),
            )
            statusText.setPadding(
                dp(16) + sysBars.left,
                dp(14),
                dp(16) + sysBars.right,
                dp(14) + sysBars.bottom,
            )
            insets
        }

        setContentView(root)
    }

    private fun startCameraProvider() {
        val future = ProcessCameraProvider.getInstance(this)
        future.addListener(
            {
                try {
                    val provider = future.get()
                    cameraProvider = provider
                    val hasBack = provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)
                    val hasFront = provider.hasCamera(CameraSelector.DEFAULT_FRONT_CAMERA)
                    if (!hasBack && hasFront) {
                        lensFacing = CameraSelector.LENS_FACING_FRONT
                    }
                    switchCameraButton.visibility = if (hasBack && hasFront) View.VISIBLE else View.GONE
                    bindCameraUseCases()
                } catch (e: Exception) {
                    statusText.text = "Camera unavailable: ${e.message ?: "unknown error"}"
                }
            },
            ContextCompat.getMainExecutor(this),
        )
    }

    private fun bindCameraUseCases() {
        val provider = cameraProvider ?: return
        val selector = CameraSelector.Builder()
            .requireLensFacing(lensFacing)
            .build()

        val preview = Preview.Builder()
            .build()
            .also { it.surfaceProvider = previewView.surfaceProvider }

        val resolutionSelector = ResolutionSelector.Builder()
            .setResolutionStrategy(
                ResolutionStrategy(
                    Size(1280, 720),
                    ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                ),
            )
            .build()

        val analysis = ImageAnalysis.Builder()
            .setResolutionSelector(resolutionSelector)
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_YUV_420_888)
            .build()
            .also { useCase ->
                useCase.setAnalyzer(analysisExecutor) { image ->
                    analyzeFrame(image)
                }
            }

        try {
            provider.unbindAll()
            torchEnabled = false
            val camera = provider.bindToLifecycle(this, selector, preview, analysis)
            activeCamera = camera
            val hasFlash = camera.cameraInfo.hasFlashUnit()
            torchButton.visibility = if (hasFlash) View.VISIBLE else View.GONE
            torchButton.setColorFilter(Color.WHITE)
        } catch (e: Exception) {
            statusText.text = "Could not start camera: ${e.message ?: "unknown error"}"
        }
    }

    private fun toggleTorch() {
        val cam = activeCamera ?: return
        if (!cam.cameraInfo.hasFlashUnit()) return
        torchEnabled = !torchEnabled
        cam.cameraControl.enableTorch(torchEnabled)
        torchButton.setColorFilter(if (torchEnabled) Color.YELLOW else Color.WHITE)
    }

    private fun switchCamera() {
        lensFacing = if (lensFacing == CameraSelector.LENS_FACING_BACK) {
            CameraSelector.LENS_FACING_FRONT
        } else {
            CameraSelector.LENS_FACING_BACK
        }
        bindCameraUseCases()
    }

    private fun analyzeFrame(image: ImageProxy) {
        try {
            if (handled.get()) return
            val yPlane = image.planes.firstOrNull() ?: return
            val buffer = yPlane.buffer
            val bytes = ByteArray(buffer.remaining())
            buffer.get(bytes)

            val decoded = QrDecodeHelper.decodeYPlane(
                yBytes = bytes,
                width = image.width,
                height = image.height,
                rowStride = yPlane.rowStride,
                pixelStride = yPlane.pixelStride,
                reader = qrReader,
            )
            if (decoded != null && handled.compareAndSet(false, true)) {
                runOnUiThread {
                    val data = Intent().putExtra(EXTRA_QR_RESULT, decoded)
                    setResult(Activity.RESULT_OK, data)
                    finish()
                }
            }
        } finally {
            image.close()
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        if (::analysisExecutor.isInitialized) {
            analysisExecutor.shutdown()
        }
    }
}
