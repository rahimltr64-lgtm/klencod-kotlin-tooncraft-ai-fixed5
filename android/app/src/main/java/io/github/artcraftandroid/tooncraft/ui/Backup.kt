package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.BackupNotice
import io.github.artcraftandroid.tooncraft.core.Session
import kotlinx.coroutines.delay

/**
 * The backup reminder over the editor: its clock moved on when the core says, its card under the
 * top bar (or the breadcrumb) while it shows, Later and Backup now, and the title-only alert a
 * backup ends in. When and where, and what the buttons do, are the core's.
 */
@Composable
fun BackupReminder(s: Session, vm: CanvasViewModel, w: Float, h: Float, shown: Boolean) {
    var notice by remember { mutableStateOf<BackupNotice?>(null) }
    LaunchedEffect(s) {
        while (true) {
            val due = s.backupDue()
            delay(((due ?: 1.0) * 1000.0).toLong().coerceIn(16L, 60_000L))
            if (s.backupDue()?.let { it <= 0.0 } == true && s.backupTick(alertUp = notice != null)) vm.changed()
        }
    }
    val card = remember(vm.version) { s.backupCard(0f) }
    if (card != null && shown) {
        val c = card.card
        Box(
            Modifier.offset(c.x.dp, c.y.dp).size(c.width.dp, c.height.dp)
                .background(rgb(card.fill).copy(alpha = card.fillAlpha), RoundedCornerShape(card.radius.dp)).blockTouches(),
        )
        card.title.let { b -> At(b.x, b.y, b.width, b.height) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(card.titleText, color = rgb(card.titleColour), fontSize = units(card.titleSize), fontFamily = Look.family, fontWeight = FontWeight.Bold, maxLines = 1)
            }
        } }
        card.message.let { b -> At(b.x, b.y, b.width, b.height) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(card.messageText, color = rgb(card.messageColour), fontSize = units(card.messageSize), fontFamily = Look.family, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
            }
        } }
        card.later.let { b -> At(b.x, b.y, b.width, b.height) {
            Box(Modifier.fillMaxSize().clickable { s.backupLater(); vm.changed() }, contentAlignment = Alignment.Center) {
                Text(card.laterText, color = rgb(card.laterColour), fontSize = units(card.laterSize), fontFamily = Look.family, maxLines = 1)
            }
        } }
        card.backup.let { b -> At(b.x, b.y, b.width, b.height) {
            Box(
                Modifier.fillMaxSize().background(rgb(card.backupFill), RoundedCornerShape(card.buttonRadius.dp)).clickable {
                    notice = s.backupProject()
                    vm.changed()
                },
                contentAlignment = Alignment.Center,
            ) {
                Text(card.backupLabel, color = rgb(card.backupText), fontSize = units(card.backupSize), fontFamily = Look.family, fontWeight = FontWeight.Bold, maxLines = 1)
            }
        } }
    }
    notice?.let { n -> TitleNotice(w, h, n.title, n.seconds) { notice = null } }
}

/** An alert holding a title alone, gone by itself after `seconds`. */
@Composable
fun TitleNotice(w: Float, h: Float, title: String, seconds: Float, message: String = "", onGone: () -> Unit) {
    LaunchedEffect(title, message) {
        delay((seconds * 1000f).toLong())
        onGone()
    }
    Alert(w, h, title, message, emptyList()) {}
}
