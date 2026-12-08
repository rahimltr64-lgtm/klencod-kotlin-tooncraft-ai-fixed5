package io.github.artcraftandroid.tooncraft

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The version code the build gives the app rises with each commit, past the one every APK had. */
class VersionCodeTest {
    private fun property(name: String): String = requireNotNull(System.getProperty(name)) { "the build passes $name" }

    private fun commits(rev: String): Int? = runCatching {
        val git = ProcessBuilder("git", "rev-list", "--count", rev).directory(File(".").absoluteFile).redirectErrorStream(true).start()
        val out = git.inputStream.bufferedReader().readText().trim()
        out.toIntOrNull().takeIf { git.waitFor() == 0 }
    }.getOrNull()

    @Test
    fun theVersionCodeIsTheCommitCountAndTheAbiAndRisesPastEveryEarlierApk() {
        val code = property("tooncraft.versionCode").toInt()
        val built = property("tooncraft.buildCommits").toInt()
        val abis = property("tooncraft.abis").split(',').filter { it.isNotBlank() }
        val abi = when (abis.singleOrNull()) {
            "armeabi-v7a" -> 1
            "arm64-v8a" -> 2
            "x86_64" -> 3
            else -> 0
        }
        assertEquals("ten times the commits, plus the ABI's digit", built * 10 + abi, code)
        assertTrue("$code passes ${property("tooncraft.lastFixedVersionCode")}", code > property("tooncraft.lastFixedVersionCode").toInt())
        if (property("tooncraft.commitsCounted").toBoolean()) {
            // the count is git's, and the commit before this one has fewer: each commit's code is higher
            assertEquals(commits("HEAD"), built)
            commits("HEAD~1")?.let { before -> assertTrue("$before before $built", before < built) }
        }
    }
}
