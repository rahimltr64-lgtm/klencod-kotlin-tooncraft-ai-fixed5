package io.github.artcraftandroid.tooncraft

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.display.DisplayManager
import android.hardware.input.InputManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.StatFs
import android.view.InputDevice
import android.view.MotionEvent
import android.view.Surface
import io.github.artcraftandroid.tooncraft.core.AxisRange
import io.github.artcraftandroid.tooncraft.core.DisplayFacts
import io.github.artcraftandroid.tooncraft.core.InputDeviceChange
import io.github.artcraftandroid.tooncraft.core.InputDeviceFacts
import io.github.artcraftandroid.tooncraft.core.displayChanged
import io.github.artcraftandroid.tooncraft.core.logInputDevice
import io.github.artcraftandroid.tooncraft.core.logInputDeviceRemoved
import io.github.artcraftandroid.tooncraft.core.logPowerSave
import io.github.artcraftandroid.tooncraft.core.logStorage
import io.github.artcraftandroid.tooncraft.core.logThermal

/**
 * What the log is told of the tablet as it changes (the core words it, bounded, and tells the display
 * only when it changed): how hot it runs and the battery saver, the input devices, the display and the
 * window on it, and the free space where the app keeps its files. Each at the start and as it changes;
 * nothing per frame or per touch. (How pens arrive, event by event, is the canvas's own.)
 */
object DeviceWatch {
    private var thermal: Any? = null
    private var power: BroadcastReceiver? = null
    private var inputs: InputManager.InputDeviceListener? = null
    private var displays: DisplayManager.DisplayListener? = null

    /** Watches from now on, telling what is there now; the activity's [stop] lets go. */
    fun start(activity: Activity) {
        stop(activity)
        val main = Handler(Looper.getMainLooper())
        val pm = activity.getSystemService(PowerManager::class.java)
        if (pm != null) {
            runCatching { logPowerSave(pm.isPowerSaveMode) }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                runCatching {
                    logThermal(pm.currentThermalStatus)
                    val l = PowerManager.OnThermalStatusChangedListener { logThermal(it) }
                    pm.addThermalStatusListener(activity.mainExecutor, l)
                    thermal = l
                }
            }
            val r = object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    runCatching { logPowerSave(pm.isPowerSaveMode) }
                }
            }
            runCatching {
                androidx.core.content.ContextCompat.registerReceiver(
                    activity.applicationContext, r, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED),
                    androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED,
                )
                power = r
            }
        }
        val im = activity.getSystemService(InputManager::class.java)
        if (im != null) {
            for (id in im.inputDeviceIds) inputDevice(id, InputDeviceChange.PRESENT)
            val l = object : InputManager.InputDeviceListener {
                override fun onInputDeviceAdded(deviceId: Int) = inputDevice(deviceId, InputDeviceChange.ADDED)
                override fun onInputDeviceChanged(deviceId: Int) = inputDevice(deviceId, InputDeviceChange.CHANGED)
                override fun onInputDeviceRemoved(deviceId: Int) {
                    runCatching { logInputDeviceRemoved(deviceId) }
                }
            }
            runCatching { im.registerInputDeviceListener(l, main); inputs = l }
        }
        val dm = activity.getSystemService(DisplayManager::class.java)
        if (dm != null) {
            val l = object : DisplayManager.DisplayListener {
                override fun onDisplayAdded(displayId: Int) {}
                override fun onDisplayRemoved(displayId: Int) {}
                override fun onDisplayChanged(displayId: Int) = display(activity)
            }
            runCatching { dm.registerDisplayListener(l, main); displays = l }
        }
        display(activity)
        storage(activity, "at the start")
    }

    /** No more watching (the activity goes). */
    fun stop(activity: Activity) {
        val pm = activity.getSystemService(PowerManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            (thermal as? PowerManager.OnThermalStatusChangedListener)?.let { runCatching { pm?.removeThermalStatusListener(it) } }
        }
        thermal = null
        power?.let { runCatching { activity.applicationContext.unregisterReceiver(it) } }
        power = null
        inputs?.let { runCatching { activity.getSystemService(InputManager::class.java)?.unregisterInputDeviceListener(it) } }
        inputs = null
        displays?.let { runCatching { activity.getSystemService(DisplayManager::class.java)?.unregisterDisplayListener(it) } }
        displays = null
    }

    /** The display and the window on it as they are now (the core tells it only if it changed). */
    @Suppress("DEPRECATION")
    fun display(activity: Activity) {
        runCatching {
            val display = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) activity.display else activity.windowManager.defaultDisplay
            val view = activity.window?.decorView
            val metrics = activity.resources.displayMetrics
            val rotation = when (display?.rotation) {
                Surface.ROTATION_90 -> 90u
                Surface.ROTATION_180 -> 180u
                Surface.ROTATION_270 -> 270u
                else -> 0u
            }
            displayChanged(DisplayFacts(
                width = (view?.width?.takeIf { it > 0 } ?: metrics.widthPixels).toUInt(),
                height = (view?.height?.takeIf { it > 0 } ?: metrics.heightPixels).toUInt(),
                density = metrics.density,
                rotation = rotation,
                refreshHz = display?.refreshRate,
                multiWindow = activity.isInMultiWindowMode,
                fullScreen = !activity.isInMultiWindowMode,
            ))
        }
    }

    /** The free space where the app keeps its files, told [when]. */
    fun storage(context: Context, `when`: String) {
        runCatching {
            val dir = context.getExternalFilesDir(null) ?: context.filesDir
            val stat = StatFs(dir.path)
            logStorage(stat.availableBytes.coerceAtLeast(0).toULong(), stat.totalBytes.coerceAtLeast(0).toULong(), `when`)
        }
    }

    /** Input device [id] as the system tells it, [change]. */
    private fun inputDevice(id: Int, change: InputDeviceChange) {
        runCatching {
            val d = InputDevice.getDevice(id) ?: return
            fun range(axis: Int): AxisRange? = d.motionRanges.firstOrNull { it.axis == axis }?.let {
                AxisRange(min = it.min, max = it.max, resolution = it.resolution)
            }
            logInputDevice(InputDeviceFacts(
                id = id,
                name = d.name ?: "",
                vendor = d.vendorId.toUInt(),
                product = d.productId.toUInt(),
                sources = d.sources.toUInt(),
                external = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) d.isExternal else false,
                pressure = range(MotionEvent.AXIS_PRESSURE),
                tilt = range(MotionEvent.AXIS_TILT),
            ), change)
        }
    }
}
