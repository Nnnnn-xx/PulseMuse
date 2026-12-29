package com.pulsemuse.android.sound

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import com.pulsemuse.android.service.DeviceControlRuntime
import com.pulsemuse.android.service.DeviceControlService
import com.pulsemuse.core.SoundCapture
import com.pulsemuse.core.SoundSnapshot
import com.pulsemuse.core.soundLevelFromRms
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.sqrt

/** Platform seam for MediaProjection consent + capture; tests substitute a fake. */
interface SoundCapturePlatform {
    val lastError: String?
    fun prepare(resultCode: Int, data: Intent?): Boolean
    fun release()
}

/**
 * Android implementation of the Rust core's [SoundCapture] foreign trait.
 *
 * Uses MediaProjection + AudioPlaybackCapture (Android 10+) to capture system
 * playback audio. It never falls back to the microphone: if consent is denied
 * or capture cannot start, [lastError] carries a clear message for the UI.
 */
class AndroidSoundCapture(
    private val context: Context,
    private val startForegroundService: () -> Unit = {
        DeviceControlService.start(context, mediaProjection = true)
    },
) : SoundCapture, SoundCapturePlatform {
    private val lock = Any()
    private var projection: MediaProjection? = null
    private var record: AudioRecord? = null
    private var worker: Thread? = null
    private val running = AtomicBoolean(false)

    @Volatile
    private var sensitivity = 50.0

    @Volatile
    private var state = SoundSnapshot(
        level = 0,
        db = -120.0,
        device = "",
        error = null,
        running = false,
    )

    @Volatile
    override var lastError: String? = null
        private set

    override fun prepare(resultCode: Int, data: Intent?): Boolean {
        stop()
        lastError = null
        if (resultCode != Activity.RESULT_OK || data == null) {
            return fail("未授权系统音频采集")
        }
        val manager = context.getSystemService(Context.MEDIA_PROJECTION_SERVICE)
            as? MediaProjectionManager
            ?: return fail("系统音频采集不可用：缺少 MediaProjection 服务")
        return try {
            // Android 14+ requires the mediaProjection foreground service to be
            // running before getMediaProjection() is called.
            val ready = CountDownLatch(1)
            DeviceControlRuntime.foregroundStarted = { ready.countDown() }
            try {
                startForegroundService()
                if (!ready.await(2, TimeUnit.SECONDS)) {
                    return fail("系统音频采集不可用：前台服务启动失败")
                }
            } finally {
                DeviceControlRuntime.foregroundStarted = null
            }
            val created = manager.getMediaProjection(resultCode, data)
                ?: return fail("系统音频采集不可用：无法创建 MediaProjection")
            created.registerCallback(object : MediaProjection.Callback() {
                override fun onStop() {
                    stop()
                }
            }, null)
            val config = AudioPlaybackCaptureConfiguration.Builder(created)
                .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                .addMatchingUsage(AudioAttributes.USAGE_GAME)
                .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                .build()
            val format = AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setSampleRate(SAMPLE_RATE)
                .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                .build()
            val minBuffer = AudioRecord.getMinBufferSize(
                SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
            )
            if (minBuffer <= 0) {
                created.stop()
                return fail("系统音频采集不可用：无法获取音频缓冲大小")
            }
            val bufferSize = max(minBuffer, SAMPLE_RATE / 5 * 2)
            val audioRecord = AudioRecord.Builder()
                .setAudioFormat(format)
                .setBufferSizeInBytes(bufferSize)
                .setAudioPlaybackCaptureConfig(config)
                .build()
            if (audioRecord.state != AudioRecord.STATE_INITIALIZED) {
                audioRecord.release()
                created.stop()
                return fail("系统音频采集不可用：无法初始化音频采集")
            }
            synchronized(lock) {
                projection = created
                record = audioRecord
            }
            true
        } catch (e: Exception) {
            fail("系统音频采集不可用：${e.message ?: "未知错误"}")
        }
    }

    private fun fail(message: String): Boolean {
        lastError = message
        state = state.copy(level = 0, db = -120.0, error = message, running = false)
        return false
    }

    override fun start() {
        val audioRecord: AudioRecord
        synchronized(lock) {
            val current = record
            if (current == null) {
                fail("系统音频采集不可用：请先授权系统音频采集")
                return
            }
            audioRecord = current
        }
        if (running.get()) return
        try {
            audioRecord.startRecording()
        } catch (e: Exception) {
            fail("启动系统音频采集失败：${e.message ?: "未知错误"}")
            return
        }
        if (audioRecord.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
            fail("启动系统音频采集失败：录音未开始")
            return
        }
        running.set(true)
        state = state.copy(
            level = 0,
            db = -120.0,
            device = "系统音频",
            error = null,
            running = true,
        )
        val thread = Thread({ captureLoop(audioRecord) }, "pulsemuse-sound").apply {
            isDaemon = true
        }
        synchronized(lock) { worker = thread }
        thread.start()
    }

    private fun captureLoop(audioRecord: AudioRecord) {
        val buffer = ShortArray(BUFFER_SAMPLES)
        var smoothed = 0.0
        try {
            while (running.get()) {
                val read = audioRecord.read(buffer, 0, buffer.size)
                if (read < 0) {
                    fail("读取系统音频失败（错误码 $read）")
                    break
                }
                if (read == 0) continue
                var sum = 0.0
                for (i in 0 until read) {
                    val sample = buffer[i] / 32768.0
                    sum += sample * sample
                }
                val rms = sqrt(sum / read)
                val db = 20.0 * log10(max(rms, 1e-6))
                val raw = soundLevelFromRms(rms, sensitivity).toDouble()
                smoothed = if (raw >= smoothed) {
                    0.6 * raw + 0.4 * smoothed
                } else {
                    0.25 * raw + 0.75 * smoothed
                }
                if (raw == 0.0 && smoothed < 0.7) smoothed = 0.0
                state = state.copy(level = smoothed.toInt(), db = db)
            }
        } catch (e: Exception) {
            fail("系统音频采集失败：${e.message ?: "未知错误"}")
        } finally {
            running.set(false)
            state = state.copy(level = 0, db = -120.0, running = false)
        }
    }

    override fun stop() {
        running.set(false)
        val thread: Thread?
        val audioRecord: AudioRecord?
        val mediaProjection: MediaProjection?
        synchronized(lock) {
            thread = worker
            worker = null
            audioRecord = record
            record = null
            mediaProjection = projection
            projection = null
        }
        if (thread != null && thread !== Thread.currentThread()) {
            runCatching { thread.join(500) }
        }
        runCatching { audioRecord?.stop() }
        runCatching { audioRecord?.release() }
        runCatching { mediaProjection?.stop() }
        state = state.copy(level = 0, db = -120.0, device = "", running = false)
    }

    override fun release() {
        stop()
    }

    override fun setSensitivity(value: Double) {
        sensitivity = if (value.isFinite()) value.coerceIn(0.0, 100.0) else 50.0
    }

    override fun snapshot(): SoundSnapshot = state

    companion object {
        private const val SAMPLE_RATE = 44100
        private const val BUFFER_SAMPLES = 2048
    }
}
