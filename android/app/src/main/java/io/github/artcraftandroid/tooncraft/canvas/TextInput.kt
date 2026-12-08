package io.github.artcraftandroid.tooncraft.canvas

import android.view.KeyEvent
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import io.github.artcraftandroid.tooncraft.core.TextMenuItem
import io.github.artcraftandroid.tooncraft.ui.clipboardText
import io.github.artcraftandroid.tooncraft.ui.copyToClipboard

/**
 * The soft keyboard's (and any input method's) way into the text being edited: what it types,
 * composes, deletes and selects goes to the core as it comes, counted as Android counts text (in
 * UTF-16 units); what it reads of the text comes from the core. Nothing is kept here.
 */
class TextInput(private val view: CanvasSurfaceView, private val vm: CanvasViewModel) : BaseInputConnection(view, false) {
    private val s get() = vm.session
    private var batch = 0

    /** A change made: the interface reads the core again and the input method hears of it (after a batch). */
    private fun done(): Boolean {
        vm.changed()
        if (batch == 0) view.inputChanged(fromInput = true)
        return true
    }

    override fun beginBatchEdit(): Boolean {
        batch++
        view.inputBatch = batch
        return true
    }

    override fun endBatchEdit(): Boolean {
        batch = (batch - 1).coerceAtLeast(0)
        view.inputBatch = batch
        if (batch == 0) view.inputChanged(fromInput = true)
        return batch > 0
    }

    override fun closeConnection() {
        batch = 0
        view.inputBatch = 0
        super.closeConnection()
    }

    override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
        val t = text?.toString().orEmpty()
        if (t.isEmpty()) {
            s.textCompose("")
            s.textFinishCompose()
        } else {
            s.textInsert(t)
        }
        placeCursor(newCursorPosition, t.length)
        return done()
    }

    override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
        val t = text?.toString().orEmpty()
        s.textCompose(t)
        placeCursor(newCursorPosition, t.length)
        return done()
    }

    /** The caret where the input method asks (1: after the text it put in, the core's own place). */
    private fun placeCursor(newCursorPosition: Int, length: Int) {
        if (newCursorPosition == 1) return
        val st = s.textInputState() ?: return
        val end = st.selectionEnd.toInt()
        val at = if (newCursorPosition > 0) end + newCursorPosition - 1 else end - length + newCursorPosition
        val clamped = at.coerceIn(0, st.text.length).toUInt()
        s.textSelectRange(clamped, clamped)
    }

    override fun setComposingRegion(start: Int, end: Int): Boolean {
        s.textComposeRegion(start.coerceAtLeast(0).toUInt(), end.coerceAtLeast(0).toUInt())
        return done()
    }

    override fun finishComposingText(): Boolean {
        s.textFinishCompose()
        return done()
    }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        s.textDeleteAround(beforeLength.coerceAtLeast(0).toUInt(), afterLength.coerceAtLeast(0).toUInt())
        return done()
    }

    override fun setSelection(start: Int, end: Int): Boolean {
        s.textSelectRange(start.coerceAtLeast(0).toUInt(), end.coerceAtLeast(0).toUInt())
        return done()
    }

    override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence {
        val st = s.textInputState() ?: return ""
        val at = minOf(st.selectionStart, st.selectionEnd).toInt().coerceIn(0, st.text.length)
        return st.text.substring((at - n).coerceAtLeast(0), at)
    }

    override fun getTextAfterCursor(n: Int, flags: Int): CharSequence {
        val st = s.textInputState() ?: return ""
        val at = maxOf(st.selectionStart, st.selectionEnd).toInt().coerceIn(0, st.text.length)
        return st.text.substring(at, (at + n.coerceAtLeast(0)).coerceAtMost(st.text.length))
    }

    override fun getSelectedText(flags: Int): CharSequence? {
        val st = s.textInputState() ?: return null
        val a = minOf(st.selectionStart, st.selectionEnd).toInt().coerceIn(0, st.text.length)
        val b = maxOf(st.selectionStart, st.selectionEnd).toInt().coerceIn(0, st.text.length)
        return if (a == b) null else st.text.substring(a, b)
    }

    override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText? {
        val st = s.textInputState() ?: return null
        return ExtractedText().apply {
            text = st.text
            startOffset = 0
            selectionStart = st.selectionStart.toInt()
            selectionEnd = st.selectionEnd.toInt()
        }
    }

    override fun sendKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) view.textKey(event)
        return true
    }

    override fun performEditorAction(actionCode: Int): Boolean {
        s.textInsert("\n")
        return done()
    }

    override fun performContextMenuAction(id: Int): Boolean {
        when (id) {
            android.R.id.selectAll -> s.textSelectAll()
            android.R.id.copy -> s.textSelected()?.let { copyToClipboard(view.context, it) }
            android.R.id.cut -> s.textMenuPick(TextMenuItem.CUT, null)?.let { copyToClipboard(view.context, it) }
            android.R.id.paste, android.R.id.pasteAsPlainText -> clipboardText(view.context)?.let { s.textInsert(it) }
            else -> return false
        }
        return done()
    }
}
