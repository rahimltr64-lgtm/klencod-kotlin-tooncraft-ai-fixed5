package io.github.artcraftandroid.tooncraft.canvas

import android.content.Context
import android.os.Build
import android.provider.Settings
import android.view.InputDevice

/*
 * What the log says of the pointers the canvas sees: each kind from each device the first time it
 * comes (its device, tool, source, what it is taken for, its pressure and the pressure range its
 * device gives), a pen's axes and buttons, and each device's first pen stroke summed up. What a
 * report of a pen that doesn't paint needs.
 */

/** Whether the system hands a pen's buttons on to apps (Android 14's Ignore all stylus button presses); null where it doesn't say. */
internal fun systemHearsStylusButtons(context: Context): Boolean? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return null
    return runCatching { Settings.Secure.getInt(context.contentResolver, "stylus_buttons_enabled", 1) != 0 }.getOrNull()
}

/** An input [device] as the log tells it: its vendor and product, and a built-in one's name (one paired over Bluetooth may carry a name its owner gave it). */
internal fun deviceFacts(device: InputDevice?): String {
    device ?: return "no device"
    val builtIn = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && !device.isExternal
    return deviceFacts(device.vendorId, device.productId, if (builtIn) device.name else null)
}

/** A device of [vendor] and [product] as the log tells it, with its [name] when it may be told. */
internal fun deviceFacts(vendor: Int, product: Int, name: String?): String =
    "device %04x:%04x%s".format(java.util.Locale.ROOT, vendor, product, name?.let { " \"$it\"" } ?: "")

/** Each kind of pointer the canvas has seen from each device, told once in the log. */
internal class PointersTold {
    private val told = HashSet<Triple<Int, Int, Int>>()

    /** Whether a pointer of [toolType] in an event from [source] of device [deviceId] is yet to be told (it counts as told now). */
    fun isNew(deviceId: Int, toolType: Int, source: Int): Boolean = told.add(Triple(deviceId, toolType, source))
}

/** Android's tool types by number. */
private val TOOL_NAMES = listOf("unknown", "finger", "stylus", "mouse", "eraser", "palm")

/**
 * What the log says of a kind of pointer the first time it comes ([what]: down, or hovering): its
 * [device], [toolType] and event [source], what the canvas takes it for ([kind]), its first
 * [pressure] and the pressure its device says it gives ([pressureAxis], least to most; null: none),
 * the [buttons] held and how big its touch is ([touchMajor] pixels).
 */
internal fun pointerFacts(
    what: String,
    device: String,
    toolType: Int,
    source: Int,
    kind: String,
    pressure: Float,
    pressureAxis: ClosedFloatingPointRange<Float>?,
    buttons: Int,
    touchMajor: Float,
): String {
    val tool = TOOL_NAMES.getOrNull(toolType) ?: "$toolType"
    val axis = pressureAxis?.let { "%.2f to %.2f".format(java.util.Locale.ROOT, it.start, it.endInclusive) } ?: "none"
    return "a pointer %s: %s, tool %s, source 0x%x, taken for %s; pressure %.3f (its device gives %s); buttons 0x%x; touch %.1f px".format(
        java.util.Locale.ROOT, what, device, tool, source, kind, pressure, axis, buttons, touchMajor,
    )
}

/** What the log says of a pen's buttons the first time the pen comes: the keys its device says they may come as, its [sources], and whether the system hands them on. */
internal fun penButtonKeysFacts(keys: List<String>, sources: Int, systemHears: Boolean?): String {
    val system = when (systemHears) {
        true -> "the system hands stylus buttons on"
        false -> "the system ignores stylus buttons (Ignore all stylus button presses is on)"
        null -> "the system says nothing of stylus buttons"
    }
    return "its buttons as keys: %s; its device's sources 0x%x; %s".format(java.util.Locale.ROOT, keys.joinToString().ifEmpty { "none said" }, sources, system)
}

/** Each pen device's buttons, as its events show them, told once in the log. */
internal class PenButtonsTold {
    private val told = HashSet<Triple<Int, Int, Int>>()

    /** Whether [buttons] held, with [actionButton] (a press's or let-go's own; 0 for other events), from device [deviceId] are yet to be told. None held and none named never are. */
    fun isNew(deviceId: Int, buttons: Int, actionButton: Int): Boolean =
        (buttons != 0 || actionButton != 0) && told.add(Triple(deviceId, buttons, actionButton))
}

/** What the log says of a pen's buttons the first time its device's events show them so. */
internal fun penButtonsFacts(action: String, buttons: Int, actionButton: Int, toolType: Int, source: Int, deviceId: Int): String {
    val tool = TOOL_NAMES.getOrNull(toolType) ?: "$toolType"
    return "a pen's buttons: 0x%x in %s (its button 0x%x), tool %s, source 0x%x, from device %d".format(
        java.util.Locale.ROOT, buttons, action, actionButton, tool, source, deviceId,
    )
}

/** Each device's first pen stroke, its pressures summed up for the log: whether the pen gives a pressure, and how much. */
internal class PenStrokesTold {
    private val told = HashSet<Int>()
    private var device: Int? = null
    private var count = 0
    private var least = 0f
    private var most = 0f

    /** A pen's stroke began on device [deviceId]: summed up if it is that device's first. */
    fun began(deviceId: Int) {
        device = deviceId.takeIf { it !in told }
        count = 0
        least = Float.POSITIVE_INFINITY
        most = Float.NEGATIVE_INFINITY
    }

    /** Whether the stroke's samples are being summed up. */
    val summing get() = device != null

    /** One of its samples' [pressure]. */
    fun sample(pressure: Float) {
        if (device == null) return
        count++
        least = minOf(least, pressure)
        most = maxOf(most, pressure)
    }

    /** The stroke lifted (or was called off): the line for the log, if it was its device's first. */
    fun lifted(): String? {
        val d = device ?: return null
        device = null
        told += d
        if (count == 0) return "the first pen stroke from device $d: no samples"
        return "the first pen stroke from device %d: %d samples, pressure %.3f to %.3f".format(java.util.Locale.ROOT, d, count, least, most)
    }
}
