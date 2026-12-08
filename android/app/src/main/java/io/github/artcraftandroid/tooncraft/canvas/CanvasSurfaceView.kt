package io.github.artcraftandroid.tooncraft.canvas

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.os.SystemClock
import android.text.InputType
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.core.view.inputmethod.EditorInfoCompat
import androidx.input.motionprediction.MotionEventPredictor
import io.github.artcraftandroid.tooncraft.core.LogLevel
import io.github.artcraftandroid.tooncraft.core.PenButtonOutcome
import io.github.artcraftandroid.tooncraft.core.Phase
import io.github.artcraftandroid.tooncraft.core.PointerKind
import io.github.artcraftandroid.tooncraft.core.PointerSample
import io.github.artcraftandroid.tooncraft.core.PredictedPoint
import io.github.artcraftandroid.tooncraft.core.SessionException
import io.github.artcraftandroid.tooncraft.core.Shortcut
import io.github.artcraftandroid.tooncraft.core.TextInputState
import io.github.artcraftandroid.tooncraft.core.TextMenuItem
import io.github.artcraftandroid.tooncraft.core.logLine
import io.github.artcraftandroid.tooncraft.ui.clipboardText
import io.github.artcraftandroid.tooncraft.ui.copyToClipboard

/**
 * The canvas: a surface the core's renderer draws into on its own thread, and the pointers as the
 * system gives them, handed to the core as they come. What they mean (a stroke, a gesture, a tap
 * to undo) is the core's to decide. While the text tool edits a text, the canvas takes the
 * keyboard: the soft keyboard types through [TextInput], a hardware keyboard's keys come here.
 */
@SuppressLint("ViewConstructor")
class CanvasSurfaceView(context: Context, private val vm: CanvasViewModel) : SurfaceView(context), SurfaceHolder.Callback {
    private var attached = false

    /** The keyboard shows for a text being edited; what the input method last heard of it. */
    private var keyboard = false
    private var told: TextInputState? = null
    /** Takes the pipette up once a pointer held still has waited long enough. */
    private var holdCheck: Runnable? = null

    /** The input method is in the middle of a batch of changes: it hears of them when the batch ends. */
    var inputBatch = 0

    /** Guesses where the pointers go next, so a stroke can be drawn ahead of the latest sample. */
    private val predictor = MotionEventPredictor.newInstance(this)

    init {
        holder.addCallback(this)
        isFocusable = true
        isFocusableInTouchMode = true
    }

    private val inputMethods get() = context.getSystemService(InputMethodManager::class.java)

    override fun onCheckIsTextEditor(): Boolean = vm.session.textEditing()

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
        val st = vm.session.textInputState() ?: return null
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_ACTION_NONE
        outAttrs.initialSelStart = st.selectionStart.toInt()
        outAttrs.initialSelEnd = st.selectionEnd.toInt()
        EditorInfoCompat.setInitialSurroundingText(outAttrs, st.text)
        told = st
        return TextInput(this, vm)
    }

    /**
     * The text being edited changed (or editing began or ended): the keyboard shows or goes, and
     * the input method hears of a new selection, or starts over on a text changed elsewhere (a
     * tap, the edit menu). [fromInput]: the input method made the change itself.
     */
    fun inputChanged(fromInput: Boolean = false) {
        val imm = inputMethods ?: return
        if (inputBatch > 0 && !fromInput) return
        val st = vm.session.textInputState()
        if (st == null) {
            if (keyboard) {
                keyboard = false
                told = null
                imm.hideSoftInputFromWindow(windowToken, 0)
                clearFocus()
            }
            return
        }
        if (!keyboard) {
            keyboard = true
            requestFocus()
            imm.restartInput(this)
            imm.showSoftInput(this, 0)
            return
        }
        val before = told
        told = st
        if (before == st) return
        if (!fromInput && before != null && before.text != st.text) {
            imm.restartInput(this)
        } else {
            imm.updateSelection(this, st.selectionStart.toInt(), st.selectionEnd.toInt(), st.composingStart, st.composingEnd)
        }
    }

    /** A hardware keyboard's key while a text is edited: typing, the caret's keys, Copy, Cut and Paste. */
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (!vm.session.textEditing() || !textKey(event)) return super.onKeyDown(keyCode, event)
        return true
    }

    /** Hands key [event] to the text being edited; whether it was the text's. */
    fun textKey(event: KeyEvent): Boolean {
        val s = vm.session
        val command = event.isCtrlPressed || event.isMetaPressed
        val name = when (event.keyCode) {
            KeyEvent.KEYCODE_DEL -> "backspace"
            KeyEvent.KEYCODE_FORWARD_DEL -> "delete"
            KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> "enter"
            KeyEvent.KEYCODE_DPAD_LEFT -> "left"
            KeyEvent.KEYCODE_DPAD_RIGHT -> "right"
            KeyEvent.KEYCODE_DPAD_UP -> "up"
            KeyEvent.KEYCODE_DPAD_DOWN -> "down"
            KeyEvent.KEYCODE_MOVE_HOME -> "home"
            KeyEvent.KEYCODE_MOVE_END -> "end"
            KeyEvent.KEYCODE_A -> if (command) "a" else null
            else -> null
        }
        when {
            name != null -> s.textKey(name, command, event.isShiftPressed)
            command && event.keyCode == KeyEvent.KEYCODE_C -> s.textSelected()?.let { copyToClipboard(context, it) }
            command && event.keyCode == KeyEvent.KEYCODE_X -> s.textMenuPick(TextMenuItem.CUT, null)?.let { copyToClipboard(context, it) }
            command && event.keyCode == KeyEvent.KEYCODE_V -> clipboardText(context)?.let { s.textInsert(it) }
            !command && event.unicodeChar >= 0x20 -> s.textInsert(String(Character.toChars(event.unicodeChar)))
            else -> return false
        }
        vm.changed()
        inputChanged()
        return true
    }

    override fun surfaceCreated(holder: SurfaceHolder) = Unit

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val s = vm.session
        if (attached) {
            s.resizeWindow(width.toUInt(), height.toUInt())
            return
        }
        val id = NativeWindows.acquire(holder.surface)
        if (id == 0L) {
            Log.e(TAG, "no native window for the surface")
            return
        }
        try {
            s.attachWindow(id.toULong(), width.toUInt(), height.toUInt())
            attached = true
        } catch (e: SessionException) {
            NativeWindows.release(id)
            Log.e(TAG, "attaching the window", e)
        }
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        vm.session.detachWindow()
        attached = false
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (penButton(e)) return true
        predictor.record(e)
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                if (e.actionMasked == MotionEvent.ACTION_DOWN) requestUnbufferedDispatch(e)
                val i = e.actionIndex
                tellPointer(e, i, "down")
                if (kind(e, i) == PointerKind.PEN) {
                    penStrokes.began(e.deviceId)
                    summedPointer = e.getPointerId(i)
                    sumPressures(e, i)
                }
                send(e, i, Phase.DOWN)
            }
            MotionEvent.ACTION_MOVE -> {
                for (i in 0 until e.pointerCount) {
                    if (penStrokes.summing && e.getPointerId(i) == summedPointer) sumPressures(e, i)
                }
                // each sample with how long ago the system took it, so the core sees them spaced as
                // they happened however late they come (a stalled thread's samples all at once)
                val now = clockNow()
                if (e.pointerCount == 1) {
                    // the samples gathered since the last event, then the event's own, in one go:
                    // the core takes every one for a smooth stroke (within a frame's budget), the
                    // last alone for the transform tool, and never keeps this thread waiting on a
                    // frame for them
                    val samples = ArrayList<PointerSample>(e.historySize + 1)
                    for (h in 0..e.historySize) samples += sample(e, 0, h, now)
                    vm.session.pointerMoves(e.getPointerId(0).toULong(), kind(e, 0), samples)
                } else {
                    // several pointers (a pinch): a place of each in turn, in the order they were
                    // taken, so that no pointer's movement seems to come before the others'
                    for (h in 0..e.historySize) {
                        for (i in 0 until e.pointerCount) {
                            vm.session.pointerMoves(e.getPointerId(i).toULong(), kind(e, i), listOf(sample(e, i, h, now)))
                        }
                    }
                }
                // the system's guesses of where they go next, drawn ahead until the next event
                predict()
            }
            // a touch the system took for a palm is called off, not lifted
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val i = e.actionIndex
                if (penStrokes.summing && e.getPointerId(i) == summedPointer) {
                    sumPressures(e, i)
                    penStrokes.lifted()?.let { logLine(LogLevel.INFO, "pen", if (canceled(e)) "$it (called off by the system: a palm)" else it) }
                }
                send(e, i, if (canceled(e)) Phase.CANCEL else Phase.UP)
            }
            MotionEvent.ACTION_CANCEL -> {
                penStrokes.lifted()?.let { logLine(LogLevel.INFO, "pen", "$it (called off by the system)") }
                for (i in 0 until e.pointerCount) send(e, i, Phase.CANCEL)
            }
            else -> return false
        }
        // a pointer held still takes the pipette up when its time comes (the core says when)
        checkHold()
        // the bars show what a stroke or tap changed once it ends (undo, the drawing's thumbnail)
        if (e.actionMasked != MotionEvent.ACTION_MOVE) vm.changed() else vm.moved()
        // a tap with the text tool may start or end editing a text: the keyboard follows
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) {
            inputChanged()
            // (a keyboard put away by hand comes back with a tap on the text)
            if (keyboard && e.actionMasked == MotionEvent.ACTION_UP) inputMethods?.showSoftInput(this, 0)
        }
        return true
    }

    /**
     * Asks the core when a pointer held still is next due to do something (take the pipette up, turn
     * a resting pen's stroke into a shape) and looks then. A stroke's latest samples may still wait
     * for the canvas's frame when it is asked: a look that came early asks again, while the time
     * lies ahead.
     */
    private fun checkHold() {
        holdCheck?.let { removeCallbacks(it) }
        holdCheck = vm.session.touchDue()?.let { due ->
            Runnable {
                holdCheck = null
                if (vm.session.touchTick()) vm.changed() else if ((vm.session.touchDue() ?: 0.0) > 0.0) checkHold()
            }.also { postDelayed(it, (due * 1000.0).toLong() + 1) }
        }
    }

    /**
     * The pen's side button pressed, hovering or touching (it stands in for a double tap on the pen):
     * what the core says Settings' Pen Button does; the colour picker shown when it says so.
     */
    private fun penButton(e: MotionEvent): Boolean {
        tellPenButtons(e)
        if (e.actionMasked != MotionEvent.ACTION_BUTTON_PRESS) return false
        if (e.actionButton != MotionEvent.BUTTON_STYLUS_PRIMARY && e.actionButton != MotionEvent.BUTTON_STYLUS_SECONDARY) return false
        when (vm.session.pressPenButton()) {
            PenButtonOutcome.SHOW_COLOUR_PICKER -> vm.panelKey(Shortcut.ColourPicker)
            PenButtonOutcome.TOOL_CHANGED -> vm.changed()
            PenButtonOutcome.NOTHING -> {}
        }
        return true
    }

    override fun onGenericMotionEvent(e: MotionEvent): Boolean = penButton(e) || super.onGenericMotionEvent(e)

    /** A pen hovering over the canvas (not a mouse): the brush's outline may show under it. */
    override fun onHoverEvent(e: MotionEvent): Boolean {
        if (penButton(e)) return true
        val tool = e.getToolType(0)
        if (tool != MotionEvent.TOOL_TYPE_STYLUS && tool != MotionEvent.TOOL_TYPE_ERASER) return super.onHoverEvent(e)
        tellPointer(e, 0, "hovering")
        when (e.actionMasked) {
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> {
                // its height up the hover range, 0 touching … 1 its top
                val range = e.device?.getMotionRange(MotionEvent.AXIS_DISTANCE, e.source)
                val d = e.getAxisValue(MotionEvent.AXIS_DISTANCE)
                val height = if (range != null && range.max > range.min) (d - range.min) / (range.max - range.min) else 0f
                vm.session.penHover(e.x, e.y, height, e.getAxisValue(MotionEvent.AXIS_TILT), e.orientation)
            }
            MotionEvent.ACTION_HOVER_EXIT -> vm.session.penHoverEnd()
        }
        vm.moved()
        return true
    }

    /** The kinds of pointer, pens' buttons and first pen strokes told in the log so far, and the pointer summed. */
    private val pointersTold = PointersTold()
    private val penButtonsTold = PenButtonsTold()
    private val penStrokes = PenStrokesTold()
    private var summedPointer = -1

    /**
     * Pointer [i] of [e], [what] it does (down, or hovering): the first of its kind from its device
     * told in the log, with what a report of a pen that doesn't paint needs (a pen's axes and the
     * keys its buttons may come as too).
     */
    private fun tellPointer(e: MotionEvent, i: Int, what: String) {
        val toolType = e.getToolType(i)
        if (!pointersTold.isNew(e.deviceId, toolType, e.source)) return
        val device = e.device
        val axis = device?.getMotionRange(MotionEvent.AXIS_PRESSURE, e.source)?.let { it.min..it.max }
        val kind = kind(e, i).name.lowercase(java.util.Locale.ROOT)
        logLine(LogLevel.INFO, "pen", pointerFacts(what, deviceFacts(device), toolType, e.source, kind, e.getPressure(i), axis, e.buttonState, e.getTouchMajor(i)))
        if (kind(e, i) == PointerKind.PEN) {
            val axes = device?.motionRanges.orEmpty().filter { it.source and e.source != 0 }.map { MotionEvent.axisToString(it.axis) }.distinct()
            logLine(LogLevel.INFO, "pen", "its axes: ${axes.joinToString().ifEmpty { "none said" }}")
            val asKeys = intArrayOf(KeyEvent.KEYCODE_STYLUS_BUTTON_PRIMARY, KeyEvent.KEYCODE_STYLUS_BUTTON_SECONDARY, KeyEvent.KEYCODE_STYLUS_BUTTON_TERTIARY, KeyEvent.KEYCODE_STYLUS_BUTTON_TAIL)
            val has = device?.hasKeys(*asKeys)
            val keys = asKeys.filterIndexed { k, _ -> has?.getOrNull(k) == true }.map { KeyEvent.keyCodeToString(it) }
            logLine(LogLevel.INFO, "pen", penButtonKeysFacts(keys, device?.sources ?: 0, systemHearsStylusButtons(context)))
        }
    }

    /** A pen's event [e]: the buttons it shows held, or names, told in the log the first time its device's events show them so. */
    private fun tellPenButtons(e: MotionEvent) {
        val own = e.actionMasked == MotionEvent.ACTION_BUTTON_PRESS || e.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE
        val named = if (own) e.actionButton else 0
        if (!penButtonsTold.isNew(e.deviceId, e.buttonState, named)) return
        val tool = (0 until e.pointerCount).map { e.getToolType(it) }.firstOrNull { it == MotionEvent.TOOL_TYPE_STYLUS || it == MotionEvent.TOOL_TYPE_ERASER } ?: e.getToolType(0)
        logLine(LogLevel.INFO, "pen", penButtonsFacts(MotionEvent.actionToString(e.action), e.buttonState, named, tool, e.source, e.deviceId))
    }

    /** The pressures of pointer [i]'s samples in [e], into the first pen stroke's sum. */
    private fun sumPressures(e: MotionEvent, i: Int) {
        for (h in 0 until e.historySize) penStrokes.sample(e.getHistoricalPressure(i, h))
        penStrokes.sample(e.getPressure(i))
    }

    /** Hands the system's guesses of where the pointers go next to the core: a stroke is drawn on
     *  to them for showing, replaced at the next event. */
    private fun predict() {
        val p = predictor.predict() ?: return
        try {
            for (i in 0 until p.pointerCount) {
                val points = ArrayList<PredictedPoint>(p.historySize + 1)
                for (h in 0 until p.historySize) {
                    points += PredictedPoint(p.getHistoricalX(i, h), p.getHistoricalY(i, h), p.getHistoricalPressure(i, h))
                }
                points += PredictedPoint(p.getX(i), p.getY(i), p.getPressure(i))
                vm.session.pointerPredicted(p.getPointerId(i).toULong(), kind(p, i), points)
            }
        } finally {
            p.recycle()
        }
    }

    private fun send(e: MotionEvent, i: Int, phase: Phase) {
        // a pen's tilt from upright and the way it leans (radians); a finger's oval says nothing of that
        val pen = kind(e, i) == PointerKind.PEN
        vm.session.pointerNow(
            e.getPointerId(i).toULong(), phase, kind(e, i), e.getX(i), e.getY(i), e.getPressure(i), e.getTouchMajor(i) / 2f,
            if (pen) e.getAxisValue(MotionEvent.AXIS_TILT, i) else 0f,
            if (pen) e.getOrientation(i) else 0f,
            ago(e, e.historySize, clockNow()),
        )
    }

    /** Pointer [i]'s sample [h] of [e] (its history's, or the event's own at the history's size). */
    private fun sample(e: MotionEvent, i: Int, h: Int, now: Long): PointerSample {
        val pen = kind(e, i) == PointerKind.PEN
        val own = h >= e.historySize
        return PointerSample(
            if (own) e.getX(i) else e.getHistoricalX(i, h),
            if (own) e.getY(i) else e.getHistoricalY(i, h),
            if (own) e.getPressure(i) else e.getHistoricalPressure(i, h),
            (if (own) e.getTouchMajor(i) else e.getHistoricalTouchMajor(i, h)) / 2f,
            if (!pen) 0f else if (own) e.getAxisValue(MotionEvent.AXIS_TILT, i) else e.getHistoricalAxisValue(MotionEvent.AXIS_TILT, i, h),
            if (!pen) 0f else if (own) e.getOrientation(i) else e.getHistoricalOrientation(i, h),
            ago(e, h, now),
        )
    }

    /** Now on the clock events are timed by: nanoseconds where events say theirs in nanoseconds, else milliseconds. */
    private fun clockNow(): Long =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) System.nanoTime() else SystemClock.uptimeMillis()

    /** How long before [now] (from [clockNow]) sample [h] of [e] was taken, seconds (the event's own at the history's size). */
    private fun ago(e: MotionEvent, h: Int, now: Long): Float {
        val own = h >= e.historySize
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val at = if (own) e.eventTimeNanos else e.getHistoricalEventTimeNanos(h)
            ((now - at) / 1e9).toFloat()
        } else {
            val at = if (own) e.eventTime else e.getHistoricalEventTime(h)
            ((now - at) / 1e3).toFloat()
        }
    }

    private fun canceled(e: MotionEvent): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && (e.flags and MotionEvent.FLAG_CANCELED) != 0

    private fun kind(e: MotionEvent, i: Int): PointerKind = when (e.getToolType(i)) {
        MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER -> PointerKind.PEN
        MotionEvent.TOOL_TYPE_MOUSE -> PointerKind.MOUSE
        else -> PointerKind.TOUCH
    }

    private companion object {
        const val TAG = "ToonCraft"
    }
}
