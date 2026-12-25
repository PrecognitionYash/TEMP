package com.rawrecorder.rawaudio

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Process
import android.os.SystemClock
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.BufferedOutputStream
import java.io.FileOutputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.sqrt

@InvokeArg
class StartArgs {
    lateinit var outputPath: String
    var format: String = "WavF32"
    lateinit var channel: Channel
}

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "recordAudio")
    ]
)
class RawAudioPlugin(private val activity: Activity) : Plugin(activity) {
    private val running = AtomicBoolean(false)
    private var recorder: AudioRecord? = null
    private var writerThread: Thread? = null
    @Volatile private var lastDurationMs: Long = 0L
    @Volatile private var lastDroppedSamples: Long = 0L

    private fun nativeSampleRate(): Int {
        val mgr = activity.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        return mgr.getProperty(AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE)?.toIntOrNull() ?: 48000
    }

    private fun supportsUnprocessed(): Boolean {
        val mgr = activity.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        return mgr.getProperty(AudioManager.PROPERTY_SUPPORT_AUDIO_SOURCE_UNPROCESSED) == "true"
    }

    private fun buildSpecObject(sampleRate: Int, rawGranted: Boolean): JSObject = JSObject().apply {
        put("deviceId", "android-default")
        put("deviceName", if (rawGranted) "AndroidUnprocessed" else "AndroidVoiceRec")
        put("sampleRate", sampleRate)
        put("channels", 1)
        put("rawModeGranted", rawGranted)
    }

    @Command
    fun listDevices(invoke: Invoke) {
        val sr = nativeSampleRate()
        val raw = supportsUnprocessed()
        val arr = JSArray().apply {
            put(JSObject().apply {
                put("id", "android-default")
                put("name", if (raw) "Device Mic (Unprocessed)" else "Device Mic (VoiceRec fallback)")
                put("isDefault", true)
                put("sampleRate", sr)
                put("channels", 1)
            })
        }
        // Invoke.resolve() only accepts JSObject?; JSArray must use resolveObject().
        invoke.resolveObject(arr)
    }

    @Command
    fun probeStream(invoke: Invoke) {
        if (getPermissionState("recordAudio") != PermissionState.GRANTED) {
            requestPermissionForAlias("recordAudio", invoke, "onProbePermission")
            return
        }
        invoke.resolve(buildSpecObject(nativeSampleRate(), supportsUnprocessed()))
    }

    @PermissionCallback
    private fun onProbePermission(invoke: Invoke) {
        if (getPermissionState("recordAudio") == PermissionState.GRANTED) {
            invoke.resolve(buildSpecObject(nativeSampleRate(), supportsUnprocessed()))
        } else {
            invoke.reject("Microphone permission (RECORD_AUDIO) denied")
        }
    }

    @SuppressLint("MissingPermission")
    @Command
    fun startCapture(invoke: Invoke) {
        if (running.get()) {
            invoke.reject("Recording is already active")
            return
        }
        if (getPermissionState("recordAudio") != PermissionState.GRANTED) {
            invoke.reject("RECORD_AUDIO permission not granted")
            return
        }
        val args = invoke.parseArgs(StartArgs::class.java)
        val sampleRate = nativeSampleRate()
        val rawGranted = supportsUnprocessed()
        // Fallback keeps capture clean when hardware lacks PROPERTY_SUPPORT_AUDIO_SOURCE_UNPROCESSED.
        val source = if (rawGranted) MediaRecorder.AudioSource.UNPROCESSED else MediaRecorder.AudioSource.VOICE_RECOGNITION
        val minBuf = AudioRecord.getMinBufferSize(sampleRate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_FLOAT)
        val rec = AudioRecord(source, sampleRate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_FLOAT, maxOf(minBuf * 2, 16384))
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            invoke.reject("AudioRecord failed to initialize")
            return
        }
        val isF32 = args.format != "WavI24"
        running.set(true)
        recorder = rec
        lastDurationMs = 0L
        lastDroppedSamples = 0L
        rec.startRecording()

        writerThread = Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            runWriterLoop(rec, args.outputPath, sampleRate, isF32, args.channel)
        }, "raw-audio-android").apply { start() }

        invoke.resolve(buildSpecObject(sampleRate, rawGranted))
    }

    @Command
    fun stopCapture(invoke: Invoke) {
        running.set(false)
        try { recorder?.stop() } catch (_: Exception) {}
        writerThread?.join(2000)
        recorder?.release()
        recorder = null
        writerThread = null
        invoke.resolve(JSObject().apply {
            put("durationMs", lastDurationMs)
            put("droppedSamples", lastDroppedSamples)
        })
    }

    private fun runWriterLoop(rec: AudioRecord, path: String, sr: Int, isF32: Boolean, ch: Channel) {
        val scratch = FloatArray(4096)
        val byteScratch = ByteArray(4096 * if (isF32) 4 else 3)
        val bb = ByteBuffer.wrap(byteScratch).order(ByteOrder.LITTLE_ENDIAN)
        var totalSamples = 0L; var dataBytes = 0L
        var winPeak = 0f; var winSq = 0.0; var winN = 0L; var clipped = false
        var lastEmit = SystemClock.elapsedRealtime()
        val bits: Short = if (isF32) 32 else 24

        BufferedOutputStream(FileOutputStream(path), 65536).use { out ->
            out.write(wavHeader(sr, 1, bits, 0L))
            while (running.get()) {
                val n = rec.read(scratch, 0, scratch.size, AudioRecord.READ_BLOCKING)
                if (n > 0) {
                    bb.clear()
                    for (i in 0 until n) {
                        val s = scratch[i]; val a = abs(s)
                        if (a > winPeak) winPeak = a
                        if (a >= 0.9999f) clipped = true
                        winSq += s.toDouble() * s.toDouble()
                        if (isF32) bb.putFloat(s) else {
                            val v = (s.coerceIn(-1f, 1f) * 8388607f).toInt()
                            bb.put((v and 0xFF).toByte()).put(((v shr 8) and 0xFF).toByte()).put(((v shr 16) and 0xFF).toByte())
                        }
                    }
                    val len = bb.position()
                    out.write(byteScratch, 0, len)
                    dataBytes += len; totalSamples += n; winN += n
                }
                val now = SystemClock.elapsedRealtime()
                if (now - lastEmit >= 50L) {
                    val rms = if (winN > 0) sqrt(winSq / winN).toFloat() else 0f
                    ch.send(JSObject().apply {
                        put("peakDbfs", dbfs(winPeak).toDouble()); put("rmsDbfs", dbfs(rms).toDouble())
                        put("elapsedMs", totalSamples * 1000L / sr)
                        put("clipped", clipped); put("droppedSamples", 0L)
                    })
                    winPeak = 0f; winSq = 0.0; winN = 0L; lastEmit = now
                }
            }
            out.flush()
        }
        patchWavSizes(path, dataBytes)
        lastDurationMs = totalSamples * 1000L / sr
        ch.send(JSObject().apply {
            put("peakDbfs", -96.0); put("rmsDbfs", -96.0)
            put("elapsedMs", lastDurationMs); put("clipped", clipped); put("droppedSamples", 0L)
        })
    }

    private fun dbfs(v: Float): Float = if (v <= 1e-5f) -96f else (20f * log10(v)).coerceIn(-96f, 0f)

    private fun wavHeader(sr: Int, ch: Int, bits: Short, dataLen: Long): ByteArray {
        val blockAlign = (ch * bits / 8).toShort()
        return ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray()); putInt((36L + dataLen).toInt()); put("WAVE".toByteArray())
            put("fmt ".toByteArray()); putInt(16); putShort(if (bits == 32.toShort()) 3.toShort() else 1.toShort())
            putShort(ch.toShort()); putInt(sr); putInt(sr * blockAlign); putShort(blockAlign); putShort(bits)
            put("data".toByteArray()); putInt(dataLen.toInt())
        }.array()
    }

    private fun patchWavSizes(path: String, dataBytes: Long) {
        RandomAccessFile(path, "rw").use { raf ->
            val hdr = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN)
            raf.seek(4); raf.write(hdr.putInt((36L + dataBytes).toInt()).array())
            hdr.clear(); raf.seek(40); raf.write(hdr.putInt(dataBytes.toInt()).array())
        }
    }
}
