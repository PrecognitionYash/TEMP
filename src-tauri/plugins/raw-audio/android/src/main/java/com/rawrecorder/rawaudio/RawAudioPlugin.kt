package com.rawrecorder.rawaudio

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ContentValues
import android.content.Context
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.Environment
import android.os.Process
import android.os.SystemClock
import android.provider.MediaStore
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
import java.io.File
import java.io.FileOutputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.channels.FileChannel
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

private data class LoopStats(val dataBytes: Long, val durationMs: Long, val clipped: Boolean)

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
            put("droppedSamples", 0L)
        })
    }

    private fun runWriterLoop(rec: AudioRecord, path: String, sr: Int, isF32: Boolean, ch: Channel) {
        val stats = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            recordToMediaStore(rec, File(path).name, sr, isF32, ch)
        } else {
            recordToFile(rec, path, sr, isF32, ch)
        }
        lastDurationMs = stats.durationMs
        ch.send(telemetryObj(-96.0, -96.0, lastDurationMs, stats.clipped))
    }

    // Android 10+ Scoped Storage: write straight to public Recordings/RawRecorder (no permission needed).
    private fun recordToMediaStore(rec: AudioRecord, fileName: String, sr: Int, isF32: Boolean, ch: Channel): LoopStats {
        val resolver = activity.contentResolver
        val baseDir = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            Environment.DIRECTORY_RECORDINGS
        } else {
            Environment.DIRECTORY_MUSIC
        }
        val values = ContentValues().apply {
            put(MediaStore.Audio.Media.DISPLAY_NAME, fileName)
            put(MediaStore.Audio.Media.MIME_TYPE, "audio/wav")
            put(MediaStore.Audio.Media.RELATIVE_PATH, "$baseDir/RawRecorder")
            put(MediaStore.Audio.Media.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, values)
            ?: return LoopStats(0L, 0L, false)
        return try {
            val stats = resolver.openFileDescriptor(uri, "rw")?.use { pfd ->
                val fos = FileOutputStream(pfd.fileDescriptor)
                val out = BufferedOutputStream(fos, 65536)
                val res = writePcmLoop(rec, out, sr, isF32, ch)
                out.flush()
                patchWavChannel(fos.channel, res.dataBytes)
                fos.fd.sync()
                res
            } ?: LoopStats(0L, 0L, false)
            if (stats.dataBytes > 0L) {
                resolver.update(uri, ContentValues().apply { put(MediaStore.Audio.Media.IS_PENDING, 0) }, null, null)
            } else {
                resolver.delete(uri, null, null)
            }
            stats
        } catch (_: Exception) {
            resolver.delete(uri, null, null)
            LoopStats(0L, 0L, false)
        }
    }

    // Android 7-9 fallback using direct app-specific storage path.
    private fun recordToFile(rec: AudioRecord, path: String, sr: Int, isF32: Boolean, ch: Channel): LoopStats =
        RandomAccessFile(path, "rw").use { raf ->
            raf.setLength(0L)
            val fos = FileOutputStream(raf.fd)
            val out = BufferedOutputStream(fos, 65536)
            val res = writePcmLoop(rec, out, sr, isF32, ch)
            out.flush()
            patchWavChannel(fos.channel, res.dataBytes)
            fos.fd.sync()
            res
        }

    private fun writePcmLoop(rec: AudioRecord, out: BufferedOutputStream, sr: Int, isF32: Boolean, ch: Channel): LoopStats {
        val scratch = FloatArray(4096)
        val byteScratch = ByteArray(4096 * if (isF32) 4 else 3)
        val bb = ByteBuffer.wrap(byteScratch).order(ByteOrder.LITTLE_ENDIAN)
        var totalSamples = 0L; var dataBytes = 0L
        var winPeak = 0f; var winSq = 0.0; var winN = 0L; var clipped = false
        var lastEmit = SystemClock.elapsedRealtime()

        out.write(wavHeader(sr, 1, if (isF32) 32 else 24))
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
                ch.send(telemetryObj(dbfs(winPeak).toDouble(), dbfs(rms).toDouble(), totalSamples * 1000L / sr, clipped))
                winPeak = 0f; winSq = 0.0; winN = 0L; lastEmit = now
            }
        }
        return LoopStats(dataBytes, totalSamples * 1000L / sr, clipped)
    }

    private fun telemetryObj(peak: Double, rms: Double, elapsedMs: Long, clipped: Boolean): JSObject =
        JSObject().apply {
            put("peakDbfs", peak); put("rmsDbfs", rms)
            put("elapsedMs", elapsedMs); put("clipped", clipped); put("droppedSamples", 0L)
        }

    private fun dbfs(v: Float): Float = if (v <= 1e-5f) -96f else (20f * log10(v)).coerceIn(-96f, 0f)

    private fun wavHeader(sr: Int, ch: Int, bits: Short): ByteArray {
        val blockAlign = (ch * bits / 8).toShort()
        return ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray()); putInt(36); put("WAVE".toByteArray())
            put("fmt ".toByteArray()); putInt(16); putShort(if (bits == 32.toShort()) 3.toShort() else 1.toShort())
            putShort(ch.toShort()); putInt(sr); putInt(sr * blockAlign); putShort(blockAlign); putShort(bits)
            put("data".toByteArray()); putInt(0)
        }.array()
    }

    private fun patchWavChannel(fc: FileChannel, dataBytes: Long) {
        val hdr = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN)
        hdr.putInt((36L + dataBytes).toInt())
        (hdr as java.nio.Buffer).flip()
        fc.write(hdr, 4L)
        (hdr as java.nio.Buffer).clear()
        hdr.putInt(dataBytes.toInt())
        (hdr as java.nio.Buffer).flip()
        fc.write(hdr, 40L)
    }
}
