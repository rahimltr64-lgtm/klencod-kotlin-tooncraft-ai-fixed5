package io.github.artcraftandroid.tooncraft.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.*
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.View
import android.widget.*
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.ImportFor
import io.github.artcraftandroid.tooncraft.core.ImportPath
import io.github.artcraftandroid.tooncraft.core.ProjectConfig
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

private val providers = arrayOf("Claude", "Gemini", "OpenAI", "OpenRouter", "متوافق مع OpenAI")
private var lastScene: String? = null

private fun secret(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (store.getKey("ai", null) as SecretKey?)?.let { return it }
    return KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
        init(KeyGenParameterSpec.Builder("ai", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes("GCM").setEncryptionPaddings("NoPadding").build())
        generateKey()
    }
}
private fun seal(s: String): String {
    val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, secret()) }
    return Base64.encodeToString(c.iv + c.doFinal(s.toByteArray()), Base64.NO_WRAP)
}
private fun unseal(s: String): String = runCatching {
    val b = Base64.decode(s, Base64.NO_WRAP)
    val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, secret(), GCMParameterSpec(128, b, 0, 12)) }
    String(c.doFinal(b, 12, b.size - 12))
}.getOrDefault("")

private class Ai(val provider: Int, val key: String, val model: String, val base: String) {
    @Volatile var connection: HttpURLConnection? = null

    fun ask(system: String, user: String): String {
        val msg = JSONObject().put("role", "user").put("content", user)
        val body = JSONObject()
        val url = when (provider) {
            0 -> { body.put("model", model).put("max_tokens", 16000).put("system", system).put("messages", JSONArray().put(msg)); "https://api.anthropic.com/v1/messages" }
            1 -> {
                fun parts(t: String) = JSONObject().put("parts", JSONArray().put(JSONObject().put("text", t)))
                body.put("systemInstruction", parts(system)).put("contents", JSONArray().put(parts(user)))
                "https://generativelanguage.googleapis.com/v1beta/models/$model:generateContent"
            }
            else -> {
                body.put("model", model).put("messages", JSONArray().put(JSONObject().put("role", "system").put("content", system)).put(msg))
                when (provider) { 2 -> "https://api.openai.com/v1"; 3 -> "https://openrouter.ai/api/v1"; else -> base.trimEnd('/') } + "/chat/completions"
            }
        }
        require(url.startsWith("https://")) { "الرابط يجب أن يبدأ بـ https" }
        val c = URL(url).openConnection() as HttpURLConnection
        connection = c
        c.requestMethod = "POST"; c.doOutput = true; c.connectTimeout = 20000; c.readTimeout = 180000
        c.setRequestProperty("Content-Type", "application/json")
        when (provider) {
            0 -> { c.setRequestProperty("x-api-key", key); c.setRequestProperty("anthropic-version", "2023-06-01") }
            1 -> c.setRequestProperty("x-goog-api-key", key)
            else -> c.setRequestProperty("Authorization", "Bearer $key")
        }
        c.outputStream.use { it.write(body.toString().toByteArray()) }
        if (c.responseCode !in 200..299) error("خطأ ${c.responseCode}: " + c.errorStream?.bufferedReader()?.readText()?.take(300))
        val r = JSONObject(c.inputStream.bufferedReader().readText())
        return when (provider) {
            0 -> r.getJSONArray("content").let { a -> (0 until a.length()).joinToString("") { a.getJSONObject(it).optString("text") } }
            1 -> r.getJSONArray("candidates").getJSONObject(0).getJSONObject("content").getJSONArray("parts").getJSONObject(0).getString("text")
            else -> r.getJSONArray("choices").getJSONObject(0).getJSONObject("message").getString("content")
        }
    }
}

private const val PROMPT = """You animate stick figures. Reply with JSON only:
{"actors":[{"color":"#000000","keys":[{"t":0.0,"p":[[x,y],...]}]}],"texts":[{"from":0,"to":2,"text":"..."}],"duration":10}
Canvas 540x960, y points down, ground near y=800. p has exactly 11 points in order: head, neck, hip, leftElbow, leftHand, rightElbow, rightHand, leftKnee, leftFoot, rightKnee, rightFoot.
t is seconds, ascending. duration is at most 30. Keep limb lengths consistent. Use a key every 0.25-1 s so motion reads well."""

/** Draws the scene as one PNG per frame, 12 a second. */
private fun render(scene: JSONObject, dir: File): List<ImportPath> {
    dir.deleteRecursively(); dir.mkdirs()
    val actors = scene.getJSONArray("actors")
    val texts = scene.optJSONArray("texts") ?: JSONArray()
    val frames = (scene.getDouble("duration").coerceIn(1.0, 30.0) * 12).toInt()
    val bitmap = Bitmap.createBitmap(540, 960, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = 8f; strokeCap = Paint.Cap.ROUND; textSize = 36f; textAlign = Paint.Align.CENTER }
    val bones = listOf(0 to 1, 1 to 2, 1 to 3, 3 to 4, 1 to 5, 5 to 6, 2 to 7, 7 to 8, 2 to 9, 9 to 10)
    return (0 until frames).map { f ->
        val t = f / 12.0
        canvas.drawColor(Color.WHITE)
        for (a in 0 until actors.length()) {
            val actor = actors.getJSONObject(a)
            val keys = actor.getJSONArray("keys")
            var i = 0
            while (i < keys.length() - 1 && keys.getJSONObject(i + 1).getDouble("t") <= t) i++
            val from = keys.getJSONObject(i)
            val to = keys.getJSONObject(minOf(i + 1, keys.length() - 1))
            val span = to.getDouble("t") - from.getDouble("t")
            val mix = if (span > 0) ((t - from.getDouble("t")) / span).coerceIn(0.0, 1.0) else 0.0
            val p = (0 until 11).map { j ->
                fun v(k: JSONObject, n: Int) = k.getJSONArray("p").getJSONArray(j).getDouble(n)
                PointF((v(from, 0) + (v(to, 0) - v(from, 0)) * mix).toFloat(), (v(from, 1) + (v(to, 1) - v(from, 1)) * mix).toFloat())
            }
            pen.color = runCatching { Color.parseColor(actor.optString("color")) }.getOrDefault(Color.BLACK)
            bones.forEach { (x, y) -> canvas.drawLine(p[x].x, p[x].y, p[y].x, p[y].y, pen) }
            canvas.drawCircle(p[0].x, p[0].y, 32f, pen)
        }
        pen.color = Color.BLACK
        for (n in 0 until texts.length()) texts.getJSONObject(n).let {
            if (t >= it.getDouble("from") && t < it.getDouble("to")) canvas.drawText(it.getString("text"), 270f, 120f, pen)
        }
        val file = File(dir, "f%04d.png".format(f))
        file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        ImportPath(file.name, file.absolutePath)
    }
}

fun showAiStudio(context: Context, vm: CanvasViewModel) {
    val prefs = context.getSharedPreferences("ai", Context.MODE_PRIVATE)
    val main = Handler(Looper.getMainLooper())
    val box = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; layoutDirection = View.LAYOUT_DIRECTION_RTL; setPadding(40, 20, 40, 20) }
    fun <T : View> add(v: T): T = v.also { box.addView(it) }
    fun field(hint: String, text: String, type: Int = 1) = add(EditText(context).apply { this.hint = hint; inputType = type; setText(text) })
    fun button(label: String, run: () -> Unit) = add(Button(context).apply { text = label; setOnClickListener { run() } })

    add(TextView(context).apply { text = "إعدادات الذكاء الاصطناعي" })
    val provider = add(Spinner(context))
    provider.adapter = ArrayAdapter(context, android.R.layout.simple_spinner_dropdown_item, providers)
    provider.setSelection(prefs.getInt("provider", 0))
    val key = field("مفتاح API", unseal(prefs.getString("key", "")!!), 129)
    val model = field("اسم النموذج", prefs.getString("model", "claude-sonnet-5-5")!!)
    val base = field("رابط API (للمزود المتوافق فقط)", prefs.getString("base", "")!!)
    var current: Ai? = null
    var run = 0
    lateinit var status: TextView
    lateinit var bar: ProgressBar
    fun cancel() { run++; current?.connection?.let { Thread { it.disconnect() }.start() }; bar.visibility = View.GONE }
    fun send(system: String, user: String, done: (String, Int) -> Unit) {
        prefs.edit().putInt("provider", provider.selectedItemPosition).putString("key", seal(key.text.toString().trim()))
            .putString("model", model.text.toString().trim()).putString("base", base.text.toString().trim()).apply()
        cancel()
        val id = run
        val ai = Ai(provider.selectedItemPosition, key.text.toString().trim(), model.text.toString().trim(), base.text.toString().trim())
        current = ai; bar.visibility = View.VISIBLE; status.text = "جارٍ العمل..."
        Thread {
            try { done(ai.ask(system, user), id) } catch (e: Exception) {
                main.post { if (id == run) { bar.visibility = View.GONE; status.text = "فشل: ${e.message}" } }
            }
        }.start()
    }
    button("اختبار الاتصال") { send("Reply with OK", "ping") { _, id -> main.post { if (id == run) { bar.visibility = View.GONE; status.text = "الاتصال ناجح" } } } }

    val prompt = field("صف المشهد، أو اكتب تعديلاً على المشهد السابق", "", 0x20001)
    listOf("ستيك مان يمشي ثم يلوّح", "اثنان يتبارزان", "ستيك مان يقفز فرحاً").forEach { example -> button(example) { prompt.setText(example) } }
    val edit = add(CheckBox(context).apply { text = "تعديل المشهد السابق"; isEnabled = lastScene != null })
    status = add(TextView(context))
    bar = add(ProgressBar(context).apply { visibility = View.GONE })
    lateinit var dialog: AlertDialog
    button("إنشاء بالذكاء الاصطناعي") {
        val user = (if (edit.isChecked) "Previous scene: $lastScene\nChange it: " else "") + prompt.text
        send(PROMPT, user) { reply, id ->
            val json = reply.substring(reply.indexOf('{'), reply.lastIndexOf('}') + 1)
            val files = render(JSONObject(json), File(context.cacheDir, "ai-frames"))
            main.post {
                if (id != run) return@post
                lastScene = json
                dialog.dismiss()
                vm.newAiProject(ProjectConfig("AI Stickman", 540u, 960u, 12u, false)) {
                    vm.session.startImport(ImportFor.IMAGE_SEQUENCE, files)
                    vm.changed()
                }
            }
        }
    }
    button("إلغاء التوليد") { cancel(); status.text = "أُلغي" }
    dialog = AlertDialog.Builder(context, android.R.style.Theme_DeviceDefault_Dialog_Alert)
        .setView(ScrollView(context).apply { addView(box) }).setNegativeButton("إغلاق", null)
        .setOnDismissListener { cancel() }.create()
    dialog.show()
}
