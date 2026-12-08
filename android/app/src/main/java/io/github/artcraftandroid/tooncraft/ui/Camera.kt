package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.Session

/**
 * The scene's camera over the canvas: its outline, and the outside darkened while playing (or
 * always). What and where come from the core (interface units). Read again whenever the session
 * changes or a pointer moves on the canvas.
 */
@Composable
fun CameraOverlayView(s: Session, vm: CanvasViewModel) {
    val o = remember(vm.version, vm.moves) { s.cameraOverlay() } ?: return
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        if (o.darken > 0f) {
            // one path of the four parts round the camera, filled once (no seams where they meet)
            val outside = Path()
            for (part in o.outside.chunked(8)) {
                for (k in 0 until part.size / 2) {
                    val x = part[2 * k] * u
                    val y = part[2 * k + 1] * u
                    if (k == 0) outside.moveTo(x, y) else outside.lineTo(x, y)
                }
                outside.close()
            }
            drawPath(outside, Color.Black.copy(alpha = o.darken.coerceIn(0f, 1f)))
        }
        val ring = Path()
        for (k in 0 until o.corners.size / 2) {
            val x = o.corners[2 * k] * u
            val y = o.corners[2 * k + 1] * u
            if (k == 0) ring.moveTo(x, y) else ring.lineTo(x, y)
        }
        ring.close()
        drawPath(ring, Color.Black, style = Stroke(o.lineWidth * u))
    }
}
