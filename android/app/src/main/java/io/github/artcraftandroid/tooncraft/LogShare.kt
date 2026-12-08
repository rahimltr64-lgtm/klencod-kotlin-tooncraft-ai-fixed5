package io.github.artcraftandroid.tooncraft

import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import io.github.artcraftandroid.tooncraft.core.LogLevel
import io.github.artcraftandroid.tooncraft.core.logLine
import io.github.artcraftandroid.tooncraft.core.shareLogFailed
import io.github.artcraftandroid.tooncraft.core.sharedLogName
import io.github.artcraftandroid.tooncraft.core.writeLogToShare
import java.io.File

/**
 * What the share sheet is handed for a file: the action, the file's kind, its address (the app's
 * file provider's), what it is about and the leave given with it to read it. Plain values, so a
 * test can see what a share is made of; [LogShare.intent] makes the system's intent of it.
 */
data class ShareRequest(val action: String, val mime: String, val stream: String, val subject: String, val flags: Int)

/**
 * Help's Share Log: the core writes the app's log as one text file (this run's and the run
 * before's, the device, the GPU, how the run before ended) into the cache's folder the app's file
 * provider hands out (res/xml/shared_files.xml), and the share sheet offers it to other apps.
 */
object LogShare {
    /** The cache's folder the file provider hands files out from (shared_files.xml's cache-path). */
    const val SHARED_FOLDER = "export"

    /** What the share is about (the mail's subject, for an app that asks). */
    const val SUBJECT = "ToonCraft's log"

    /** The app's file provider's authority for [packageName] (the manifest's `${applicationId}.files`). */
    fun authority(packageName: String) = "$packageName.files"

    /** The share of the log's file at [uri] (the file provider's `content://` address). */
    fun request(uri: String) = ShareRequest(Intent.ACTION_SEND, "text/plain", uri, SUBJECT, Intent.FLAG_GRANT_READ_URI_PERMISSION)

    /** The share sheet for [request]. */
    fun intent(request: ShareRequest): Intent {
        val send = Intent(request.action)
            .setType(request.mime)
            .putExtra(Intent.EXTRA_STREAM, request.stream.toUri())
            .putExtra(Intent.EXTRA_SUBJECT, request.subject)
            .addFlags(request.flags)
        return Intent.createChooser(send, null)
    }

    /**
     * Makes the log ready to share off the main thread (the core reads both runs' logs) and offers
     * it through the share sheet; [failed] hears, on the main thread, what to say when it couldn't
     * be made ready.
     */
    fun share(context: Context, failed: (String) -> Unit) {
        val main = Handler(Looper.getMainLooper())
        Thread({
            val file = File(File(context.cacheDir, SHARED_FOLDER), sharedLogName())
            val written = runCatching { writeLogToShare(file.path) }.getOrDefault(false)
            main.post {
                val shared = written && runCatching {
                    val uri = FileProvider.getUriForFile(context, authority(context.packageName), file)
                    context.startActivity(intent(request(uri.toString())))
                }.onFailure { logLine(LogLevel.WARNING, "share log", "the share sheet: $it") }.isSuccess
                if (!shared) failed(shareLogFailed())
            }
        }, "tooncraft-log-share").start()
    }
}
