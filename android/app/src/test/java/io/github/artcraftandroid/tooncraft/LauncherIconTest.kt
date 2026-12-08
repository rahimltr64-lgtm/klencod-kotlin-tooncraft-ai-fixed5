package io.github.artcraftandroid.tooncraft

import java.io.File
import javax.imageio.ImageIO
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The launcher icon shows on every launcher: its background opaque to each edge, its monochrome (what a
 * themed launcher tints) solid wherever the mark has ink, and it is the app's only launcher icon. (The
 * tests run in the app's module folder.)
 */
class LauncherIconTest {
    private val densities = listOf("mdpi" to 1.0, "hdpi" to 1.5, "xhdpi" to 2.0, "xxhdpi" to 3.0, "xxxhdpi" to 4.0)

    private fun alpha(argb: Int) = argb ushr 24

    @Test
    fun everyLayerIsWholeAndTheMonochromeIsSolid() {
        val xml = File("src/main/res/mipmap-anydpi/ic_launcher.xml").readText()
        for (layer in listOf("background", "foreground", "monochrome")) {
            assertTrue("the adaptive icon names its $layer", "@drawable/ic_launcher_$layer" in xml)
        }
        for ((bucket, scale) in densities) {
            val side = Math.round(108 * scale).toInt()
            val read = { name: String -> ImageIO.read(File("src/main/res/drawable-$bucket/ic_launcher_$name.png")) }
            val background = read("background")
            val foreground = read("foreground")
            val monochrome = read("monochrome")
            for (picture in listOf(background, foreground, monochrome)) {
                assertEquals(bucket, side, picture.width)
                assertEquals(bucket, side, picture.height)
            }
            var inked = 0
            var faint = 0
            val inks = { x: Int, y: Int -> alpha(foreground.getRGB(x, y)) >= 64 }
            for (y in 0 until side) {
                for (x in 0 until side) {
                    assertEquals("$bucket background at $x, $y", 255, alpha(background.getRGB(x, y)))
                    // the mark's body (its ink, faint or not, all round the pixel, so not its smoothed
                    // edge): the monochrome whole there (but for the few levels resampling takes off)
                    val body = x in 1 until side - 1 && y in 1 until side - 1 &&
                        (-1..1).all { dy -> (-1..1).all { dx -> inks(x + dx, y + dy) } }
                    if (body) {
                        inked++
                        if (alpha(monochrome.getRGB(x, y)) < 240) faint++
                    }
                }
            }
            assertTrue("$bucket: the mark has ink ($inked pixels)", inked > side * side / 50)
            assertEquals("$bucket: monochrome pixels faint where the mark has ink", 0, faint)
        }
    }

    @Test
    fun theAdaptiveIconIsTheOnlyOne() {
        // the app needs Android 9, where every launcher, file manager and installer puts the adaptive
        // icon together: a plain picture beside it would never be shown
        val manifest = File("src/main/AndroidManifest.xml").readText()
        assertTrue("the app's icon", "android:icon=\"@mipmap/ic_launcher\"" in manifest)
        assertTrue("the app's round icon", "android:roundIcon=\"@mipmap/ic_launcher\"" in manifest)
        for ((bucket, _) in densities) {
            assertTrue("no plain picture in mipmap-$bucket", !File("src/main/res/mipmap-$bucket/ic_launcher.png").exists())
        }
    }
}
