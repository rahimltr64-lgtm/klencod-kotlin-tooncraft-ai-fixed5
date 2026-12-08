package io.github.artcraftandroid.tooncraft

import android.content.Intent
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LogShareTest {
    @Test
    fun theShareSheetIsHandedTheLogAsTextWithLeaveToReadIt() {
        val uri = "content://io.github.artcraftandroid.tooncraft.debug.files/export/tooncraft-log.txt"
        val request = LogShare.request(uri)
        assertEquals(Intent.ACTION_SEND, request.action)
        assertEquals("android.intent.action.SEND", request.action)
        assertEquals("text/plain", request.mime)
        assertEquals(uri, request.stream)
        assertEquals("ToonCraft's log", request.subject)
        // the app that takes it may read it, and nothing more
        assertEquals(Intent.FLAG_GRANT_READ_URI_PERMISSION, request.flags)
        assertEquals(1, request.flags)
    }

    @Test
    fun theLogIsWrittenWhereTheAppsFileProviderHandsFilesOut() {
        // (the tests run in the app's module folder)
        val paths = File("src/main/res/xml/shared_files.xml").readText()
        val folder = Regex("""<cache-path\s+name="[^"]*"\s+path="([^"]*)"""").findAll(paths).map { it.groupValues[1].trimEnd('/') }.toList()
        assertTrue("the provider's cache folders: $folder", LogShare.SHARED_FOLDER in folder)
        val manifest = File("src/main/AndroidManifest.xml").readText()
        assertTrue(manifest.contains("android:authorities=\"\${applicationId}.files\""))
        assertEquals("io.github.artcraftandroid.tooncraft.debug.files", LogShare.authority("io.github.artcraftandroid.tooncraft.debug"))
    }
}
