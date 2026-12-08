package io.github.artcraftandroid.tooncraft.canvas

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import android.app.Application
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.provider.OpenableColumns
import android.util.Log
import androidx.core.content.FileProvider
import androidx.lifecycle.AndroidViewModel
import io.github.artcraftandroid.tooncraft.core.FileException
import io.github.artcraftandroid.tooncraft.core.ImportPath
import io.github.artcraftandroid.tooncraft.core.ProjectLibrary
import io.github.artcraftandroid.tooncraft.core.ProjectConfig
import io.github.artcraftandroid.tooncraft.core.ProjectsImportReport
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.SettingsTab
import io.github.artcraftandroid.tooncraft.core.projectsImportEndings
import io.github.artcraftandroid.tooncraft.ui.Look
import io.github.artcraftandroid.tooncraft.ui.copyPicked
import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Keeps the core's session and the projects' library across configuration changes (turning the
 * tablet, a new density), and tells the interface when to read them again. The projects live in
 * the app's own files (`projects/`, one file each): the one open when the app last went away opens
 * again; otherwise the app starts on the projects screen. The open project is saved when the core's
 * clock says (every 30 seconds while the app is in front and something changed), whenever the app
 * stops being in front, and when the editor goes back to the projects: always on one thread of its
 * own at background priority, one save after another, so drawing and playback never wait for one.
 */
class CanvasViewModel(app: Application) : AndroidViewModel(app) {
    /** The project open in the editor. */
    val session: Session = Session()

    /**
     * The plugins (crates/core plugins.rs), kept in the app's own files (`plugins/`), working on the
     * session: woken from a plugin's thread when one changed something the interface shows, read
     * again on the main thread then.
     */
    val plugins: io.github.artcraftandroid.tooncraft.core.Plugins =
        io.github.artcraftandroid.tooncraft.core.Plugins(File(app.filesDir, "plugins").absolutePath).also { p ->
            session.usePlugins(p)
            p.usePlatform(AndroidPluginPlatform { Handler(Looper.getMainLooper()).post { pluginsWoke() } })
            // the folders picked for plugins' folder controls, through the system's document trees
            p.useFolderAccess(SystemFolders(app))
        }

    /** Moves on whenever the plugins may have changed what the interface shows. */
    var pluginsVersion by mutableIntStateOf(0)
        private set

    /** The plugins' list or a card changed here: read again. */
    fun pluginsChanged() {
        pluginsVersion++
        // a plugin may have set the interface's colours
        Look.follow(session)
        changed()
    }

    /** A plugin changed something: the commands only the interface can do done, as their keys do them. */
    private fun pluginsWoke() {
        for (shortcut in plugins.takeCommands()) interfaceShortcut(shortcut)
        // plugins brought projects in or changed them: the projects screen looks again
        if (plugins.takeGalleryChanged()) changed()
        pluginsChanged()
    }

    /** What the interface does itself for [shortcut] (a key, or a plugin's command): its pages, panels and fullscreen. */
    fun interfaceShortcut(shortcut: io.github.artcraftandroid.tooncraft.core.Shortcut) {
        when (shortcut) {
            io.github.artcraftandroid.tooncraft.core.Shortcut.Fullscreen -> fullscreen = !fullscreen
            io.github.artcraftandroid.tooncraft.core.Shortcut.Settings -> openSettings(toFill = false)
            io.github.artcraftandroid.tooncraft.core.Shortcut.Export -> openExport()
            io.github.artcraftandroid.tooncraft.core.Shortcut.Library -> openLibrary()
            io.github.artcraftandroid.tooncraft.core.Shortcut.ColourPicker,
            io.github.artcraftandroid.tooncraft.core.Shortcut.DrawingLayerList,
            io.github.artcraftandroid.tooncraft.core.Shortcut.Properties,
            io.github.artcraftandroid.tooncraft.core.Shortcut.CloseMenu,
            -> panelKey(shortcut)
            else -> {}
        }
    }

    /** The projects screen's library (the project file kept before it joins it). */
    val library: ProjectLibrary = ProjectLibrary(File(app.filesDir, "projects").absolutePath).also { plugins.useProjectLibrary(it) }

    /** The projects screen shows (else the editor). */
    var showingProjects by mutableStateOf(false)

    /** Something went wrong, to say on the projects screen. */
    var message by mutableStateOf<String?>(null)

    /** The log couldn't be made ready to share from the editor's Help card: what to say. */
    var logTrouble by mutableStateOf<String?>(null)

    /** A project an Import made, for the projects screen to scroll into sight. */
    var showItem by mutableStateOf<String?>(null)

    /** The damaged project whose popover shows on the projects screen, and where its picture is. */
    var damaged by mutableStateOf<io.github.artcraftandroid.tooncraft.ui.DamagedAt?>(null)

    /** Each cell's picture as last laid out, for the popover Edit opens. */
    val pictures = HashMap<String, io.github.artcraftandroid.tooncraft.ui.DamagedAt>()

    /** A title-only alert the projects screen shows for a while (a restore that couldn't be made). */
    var notice by mutableStateOf<String?>(null)

    /** What a tap (or Edit) on a cell came to: a project opened, or a damaged one's popover at [picture]. */
    fun tapped(outcome: io.github.artcraftandroid.tooncraft.core.TapOutcome, picture: io.github.artcraftandroid.tooncraft.ui.DamagedAt) {
        when (outcome) {
            is io.github.artcraftandroid.tooncraft.core.TapOutcome.OpenProject -> open(outcome.path)
            is io.github.artcraftandroid.tooncraft.core.TapOutcome.DamagedMenu -> damaged = picture
            else -> {}
        }
        changed()
    }

    private val main = Handler(Looper.getMainLooper())

    /** The thread saves run on: one at a time, below the screen's threads. */
    private val saver: ExecutorService = Executors.newSingleThreadExecutor { job ->
        Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
            job.run()
        }, "tooncraft-save")
    }

    /** The clock's save waits on the saver (none is asked for again until it has run). */
    private val autosaveWaiting = AtomicBoolean(false)

    /** The app is in front: the clock's saves are looked at. */
    private var autosaving = false

    private val autosaveTick = object : Runnable {
        override fun run() {
            if (!autosaving) return
            val due = session.autosaveDue()
            if (due != null && due <= 0.0 && autosaveWaiting.compareAndSet(false, true)) {
                saver.execute {
                    try {
                        session.autosave()
                    } catch (e: FileException) {
                        Log.e(TAG, "saving the project", e)
                        saveFailed()
                    } finally {
                        autosaveWaiting.set(false)
                    }
                }
            }
            // looked at every second at most: a save the core makes due at once (a scene opened) goes soon
            main.postDelayed(this, ((due ?: 1.0) * 1000.0).toLong().coerceIn(250L, 1_000L))
        }
    }

    /** The app came to the front: the clock's saves start being looked at. */
    fun resumeAutosave() {
        if (autosaving) return
        autosaving = true
        main.post(autosaveTick)
    }

    /** The app stopped being in front: no clock saves until it is again. */
    fun pauseAutosave() {
        autosaving = false
        main.removeCallbacks(autosaveTick)
    }

    /** The bars hidden (the fullscreen button, or its shortcut). */
    var fullscreen by mutableStateOf(false)

    /** The Settings sheet shows, on this tab (at the Fill card when [settingsToFill]). */
    var settingsTab by mutableStateOf<SettingsTab?>(null)

    /** A Help page shows over the screen (its row's place in the Help card), or Leave a Review's question. */
    var helpPage by mutableStateOf<UInt?>(null)
    var helpAsking by mutableStateOf(false)
    var settingsToFill by mutableStateOf(false)

    /** Opens Settings: on the tab last shown, or (the fill tool's More) Tools at the Fill card. */
    fun openSettings(toFill: Boolean) {
        settingsToFill = toFill
        settingsTab = if (toFill) SettingsTab.TOOLS else session.settingsTab()
    }

    /** The Export page shows. */
    var exporting by mutableStateOf(false)

    /** The effect being renamed in place: the row's (or the drawing layer's) effects, its id. */
    var renamingEffect by mutableStateOf<Pair<Boolean, ULong>?>(null)

    /** The Library sheet shows. */
    var clipLibrary by mutableStateOf(false)
        private set

    /** Opens the Library sheet: on the tab it was left on, out of select mode, no search. */
    fun openLibrary() {
        session.openClipLibrary()
        clipLibrary = true
        changed()
    }

    fun closeLibrary() {
        clipLibrary = false
        // the Library's Export: the page on what it asked for
        if (session.openLibraryExport()) exporting = true
        changed()
    }

    /** Opens the Export page on the project as it is. */
    fun openExport() {
        session.exportOpen()
        exporting = true
        changed()
    }

    /** Runs [block] on the main thread, then reads the session again. */
    fun post(block: () -> Unit) {
        main.post {
            block()
            changed()
        }
    }

    /** Moves on whenever the session may have changed: what the interface shows is read again. */
    var version by mutableIntStateOf(0)
        private set

    /** The last key for the editor's own panels and menus (the colour picker, the Layers panel,
     * Properties, Close Menu), and a count moving on with each, for the editor to act on. */
    var panelShortcut: io.github.artcraftandroid.tooncraft.core.Shortcut? = null
        private set
    var panelKeys by mutableIntStateOf(0)
        private set

    fun panelKey(shortcut: io.github.artcraftandroid.tooncraft.core.Shortcut) {
        panelShortcut = shortcut
        panelKeys++
    }

    fun changed() {
        version++
        // a Paste asked for the picture another app copied: read in off this thread, then pasted
        if (session.takeSystemPaste()) pasteFromClipboard()
    }

    /** Tells the core whether the system's clipboard holds a picture another app copied, and which copy (in front only: the system lets only the app in front read it). */
    fun lookAtClipboard() {
        val clipboard = getApplication<Application>().getSystemService(ClipboardManager::class.java) ?: return
        val desc = runCatching { clipboard.primaryClipDescription }.getOrNull()
        val picture = desc != null && (0 until desc.mimeTypeCount).any { desc.getMimeType(it).startsWith("image/") }
        session.noteSystemPicture(if (picture) desc!!.timestamp.toULong() else null)
    }

    /** The clipboard's picture read in (its file's bytes) and pasted as a layer of its own. */
    private fun pasteFromClipboard() {
        val app = getApplication<Application>()
        val uri = runCatching {
            val clip = app.getSystemService(ClipboardManager::class.java)?.primaryClip
            (0 until (clip?.itemCount ?: 0)).firstNotNullOfOrNull { clip?.getItemAt(it)?.uri }
        }.getOrNull()
        if (uri == null) {
            // gone since: Paste takes what was copied here
            session.noteSystemPicture(null)
            if (session.paste()) changed()
            return
        }
        saver.execute {
            val bytes = runCatching { app.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
            main.post {
                if (bytes != null && session.pastePicture(bytes)) {
                    changed()
                } else {
                    message = "The picture on the clipboard couldn't be pasted"
                }
            }
        }
    }

    /** Moves on with each pointer move on the canvas: what follows a drag (the transform tool's gizmo) is read again. */
    var moves by mutableIntStateOf(0)
        private set

    fun moved() {
        moves++
    }

    /** A project is being opened: the projects screen shows "Opening" over it until it is. */
    var opening by mutableStateOf(false)
        private set

    /** The thread projects are opened on: reading a large one takes a while, and the screen never waits for it. */
    private val openThread: ExecutorService = Executors.newSingleThreadExecutor { job -> Thread(job, "tooncraft-open") }
    private val opener = Opener({ openThread.execute(it) }, { main.post(it) })

    init {
        // the brush library and the brushes each tool holds, kept in the app's files
        session.setBrushFolder(File(app.filesDir, "brushes").absolutePath)
        // the palettes, the recent colours and the colour picker's page, beside the brushes
        session.setPaletteFolder(File(app.filesDir, "palettes").absolutePath)
        // the undo history's oldest pictures, moved out of memory past its share
        session.setUndoFolder(File(app.cacheDir, "undo").absolutePath)
        // the settings the core keeps (the fill tool's among them)
        session.setSettingsFolder(File(app.filesDir, "settings").absolutePath)
        // the fonts text layers can name: those imported (kept in the app's Fonts folder), then the
        // system's, read off the main thread (only their names; text in them drawn again after)
        // the system's movie decoder, its movies written beside the app's other passing files
        session.setVideoDecoder(io.github.artcraftandroid.tooncraft.video.VideoServices(), File(app.cacheDir, "videos").absolutePath)
        // how much memory was free at the start (large movies count twice when short of it)
        val memory = android.app.ActivityManager.MemoryInfo()
        app.getSystemService(android.app.ActivityManager::class.java)?.getMemoryInfo(memory)
        if (memory.availMem > 0) session.setDeviceMemory(memory.availMem.toULong())
        // the memory the project's pictures may be unpacked into: from the device's, what is free and the app's share
        tellMemory(memory)
        session.setFontFolder(File(app.filesDir, "Fonts").absolutePath)
        // the reader's languages: which of the system's fallback fonts draws characters a font lacks
        session.setLanguages(android.os.LocaleList.getDefault().toLanguageTags().split(",").filter { it.isNotBlank() })
        Thread {
            if (session.useSystemFonts() > 0u) android.os.Handler(android.os.Looper.getMainLooper()).post { changed() }
        }.start()
        // the interface's colours: the theme those settings pick
        Look.follow(session)
        // the project open when the app last went away opens again (unless its open never showed:
        // then the projects screen says why)
        val last = library.reopen()
        library.reopenNotice()?.let { message = it }
        showingProjects = true
        if (last != null) open(last)
    }

    /**
     * Tells the core the device's memory as the system says it now ([memory]: read now when not given): all of
     * it, what is free and the most the system means the app to take (the pictures' budget is made from them).
     */
    fun tellMemory(memory: android.app.ActivityManager.MemoryInfo? = null) {
        val info = memory ?: android.app.ActivityManager.MemoryInfo().also {
            getApplication<Application>().getSystemService(android.app.ActivityManager::class.java)?.getMemoryInfo(it)
        }
        val app = Runtime.getRuntime().maxMemory().takeIf { it in 1 until Long.MAX_VALUE } ?: 0L
        session.setMemory(info.totalMem.coerceAtLeast(0).toULong(), info.availMem.coerceAtLeast(0).toULong(), app.toULong())
    }

    /**
     * Opens the project file at [path] in the editor, read on a thread of its own (the projects screen shows
     * "Opening" meanwhile): the editor comes on once it is open, or the projects screen says why it couldn't be.
     */
    fun open(path: String) {
        // (whether it fits is weighed against the memory free now)
        tellMemory()
        val started = opener.open(path, { session.openProject(it) }) { e ->
            opening = false
            if (e == null) {
                showingProjects = false
                settleWhenShown()
            } else {
                // never the app taken down by a file: what went wrong is told and logged, and the
                // project isn't one to open again next time
                // (the core logs a file's failure itself, the file said by its kind alone)
                if (e !is FileException) io.github.artcraftandroid.tooncraft.RunLog.failed("opening a project", e)
                library.closed()
                message = "The project couldn't be opened: ${e.message ?: e.javaClass.simpleName}"
                showingProjects = true
            }
            changed()
        }
        if (started) {
            opening = true
            changed()
        }
    }

    /** Tells the library once the opened project's first frame has been drawn: the next run may open it again. */
    private fun settleWhenShown() {
        val look = object : Runnable {
            override fun run() {
                if (showingProjects || opening) return
                if (session.projectShown()) library.settled() else main.postDelayed(this, 200)
            }
        }
        main.postDelayed(look, 200)
    }

    /** Back to the projects screen, once the project is saved and let go of. */
    fun toProjects() {
        saver.execute {
            try {
                session.closeProject()
                main.post {
                    library.closed()
                    showingProjects = true
                    changed()
                }
            } catch (e: FileException) {
                // never left with changes that couldn't be saved: the editor stays
                Log.e(TAG, "saving the project", e)
                saveFailed()
            }
        }
    }

    /** The open project couldn't be saved: what the core says to tell, once a run of failures. */
    var saveTrouble by mutableStateOf<io.github.artcraftandroid.tooncraft.core.SaveTrouble?>(null)

    /** A save of the open project failed (on the saver's thread): the alert, if the core says to tell it. */
    private fun saveFailed() {
        io.github.artcraftandroid.tooncraft.DeviceWatch.storage(getApplication<android.app.Application>(), "as a save failed")
        val told = session.saveTrouble() ?: return
        main.post {
            saveTrouble = told
            changed()
        }
    }

    /** Saves the project open back to its file (if it changed), on the saver's thread. */
    fun save() {
        saver.execute {
            try {
                session.save()
            } catch (e: FileException) {
                Log.e(TAG, "saving the project", e)
                saveFailed()
            }
        }
    }

    /** Create in the New Project sheet: the project made and opened. */
    fun create(config: ProjectConfig) {
        try {
            open(library.create(config))
        } catch (e: FileException) {
            message = "The project couldn't be made: ${e.message}"
            changed()
        }
    }

    /** Saves and closes the project open, makes a new one, and runs [ready] once it is open. */
    fun newAiProject(config: ProjectConfig, ready: () -> Unit) {
        saver.execute {
            try {
                session.save()
                session.closeProject()
            } catch (e: FileException) {
                Log.e(TAG, "saving the project", e)
                saveFailed()
                return@execute
            }
            main.post {
                library.closed()
                showingProjects = true
                create(config)
                val wait = object : Runnable {
                    override fun run() {
                        if (opening) main.postDelayed(this, 200) else if (!showingProjects) ready()
                    }
                }
                main.post(wait)
            }
        }
    }

    /** A new folder, named "Unnamed"; its id, to rename it at once. */
    fun addFolder(): String? = try {
        library.addFolder().also { changed() }
    } catch (e: FileException) {
        message = "The folder couldn't be made: ${e.message}"
        changed()
        null
    }

    fun rename(id: String, name: String) {
        try {
            library.rename(id, name)
        } catch (e: FileException) {
            message = "It couldn't be renamed: ${e.message}"
        }
        library.setSelecting(false)
        changed()
    }

    fun duplicateSelected() {
        try {
            library.duplicateSelected()
        } catch (e: FileException) {
            message = "Not everything could be duplicated: ${e.message}"
        }
        changed()
    }

    /** The delete alert's Delete: the items it named go for good. */
    fun deleteItems(ids: List<String>) {
        try {
            library.deleteItems(ids)
        } catch (e: FileException) {
            message = "Not everything could be deleted: ${e.message}"
        }
        changed()
    }

    /** The picked files copied for the Import under way, let go of once it is over. */
    private var importCopies: List<ImportPath> = emptyList()

    /**
     * Import: the files the system's picker gave (or dropped on the screen: [dropped], those of the
     * kinds Import takes), copied where the core reads them and taken in under the progress sheet
     * as the core says (projects into the open folder, brushes and fonts to the app's own, a PSD a
     * new project at the top, opened when it was the only file); [done] once they are copied.
     */
    fun importFiles(context: Context, uris: List<Uri>, dropped: Boolean = false, done: () -> Unit = {}) {
        if (uris.isEmpty()) return done()
        val endings = projectsImportEndings()
        Thread {
            val kept = if (dropped) {
                uris.filter { endings.contains(displayName(context, it).substringAfterLast('.', "").lowercase()) }
            } else {
                uris
            }
            val files = copyPicked(context, kept)
            done()
            main.post {
                startImport(files)
                changed()
            }
        }.start()
    }

    /** The copied [files] taken in by the projects screen's Import, under its progress sheet. */
    private fun startImport(files: List<ImportPath>) {
        if (files.isEmpty()) return
        if (library.startImport(session, files)) {
            importCopies = importCopies + files
        } else {
            files.forEach { File(it.path).delete() }
        }
    }

    /**
     * What the projects screen's Import did, once it is over: the first file it couldn't take (or
     * a note) told, the PSD's new project opened when the core says, the one project file picked
     * scrolled into sight, the copies let go of.
     */
    fun imported(report: ProjectsImportReport) {
        val copies = importCopies
        importCopies = emptyList()
        Thread { copies.forEach { File(it.path).delete() } }.start()
        report.message?.let { if (message == null) message = it }
        report.open?.let { open(it) }
        showItem = report.show
        changed()
    }

    /**
     * A file another app opened with this one or shared to it (a project, PSD, brush, brush
     * collection, palette, another app's brush file or font): taken in as the projects screen's
     * Import takes one picked file (under its progress sheet), the editor's project saved and let go
     * of first, and a PSD's new project opened.
     */
    fun openShared(context: Context, uri: Uri) {
        val editing = !showingProjects
        saver.execute {
            if (editing) session.closeProject()
            val files = copyPicked(context, listOf(uri))
            main.post {
                if (editing) {
                    library.closed()
                    showingProjects = true
                }
                if (files.isEmpty()) message = "${displayName(context, uri)} couldn't be imported: it couldn't be read"
                startImport(files)
                changed()
            }
        }
    }

    /** The name a picked or shared file goes by. */
    private fun displayName(context: Context, uri: Uri): String =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        } ?: uri.lastPathSegment ?: uri.toString()

    /** Export: the checked projects handed to the system's share sheet. */
    fun exportSelected(context: Context) {
        val files = library.exportSelected()
        changed()
        share(context, files)
    }

    /** The damaged project popover's Export (its alert answered OK): its file as it is, shared. */
    fun exportDamaged(context: Context, id: String) {
        share(context, listOfNotNull(library.exportDamaged(id)))
    }

    /** Project files handed to the system's share sheet. */
    private fun share(context: Context, files: List<io.github.artcraftandroid.tooncraft.core.ExportFile>) {
        if (files.isEmpty()) return
        val dir = File(context.cacheDir, "export").apply {
            deleteRecursively()
            mkdirs()
        }
        val uris = ArrayList<Uri>()
        for (f in files) {
            val copy = File(dir, f.fileName)
            try {
                File(f.path).copyTo(copy, overwrite = true)
                uris.add(FileProvider.getUriForFile(context, context.packageName + ".files", copy))
            } catch (e: Exception) {
                io.github.artcraftandroid.tooncraft.RunLog.failed("exporting a file", e)
                message = "${f.fileName} couldn't be exported: ${e.message}"
            }
        }
        if (uris.isEmpty()) return
        val send = if (uris.size == 1) {
            Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris[0])
        } else {
            Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
        }
        send.type = "application/octet-stream"
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        context.startActivity(Intent.createChooser(send, null))
    }

    override fun onCleared() {
        plugins.stopAll()
        pauseAutosave()
        saver.shutdown()
        session.detachWindow()
        session.close()
        library.close()
    }

    private companion object {
        const val TAG = "ToonCraft"
    }
}
