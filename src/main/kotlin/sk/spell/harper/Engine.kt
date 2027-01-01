package sk.spell.harper

import android.content.Context
import android.content.SharedPreferences
import android.net.Uri
import android.os.Handler
import android.os.LocaleList
import android.os.Looper
import android.util.Log
import java.io.File
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

/** What the service and the settings screen share: the files, the settings, the native checker. */
internal object Engine {
    const val AUTO = "auto"

    /** How long a language other than [home] stays in memory unused. */
    const val KEEP_MS = 2 * 60 * 1000
    private const val TAG = "Harper"
    private const val RECOGNIZED = "recognized"

    data class Language(val id: String, val name: String, val version: String, val origin: String)

    data class Problem(
        val start: Int,
        val length: Int,
        val spelling: Boolean,
        val replacements: List<String>,
    )

    private var ready: Boolean? = null

    private fun bundledDir(context: Context) = File(context.filesDir, "bundled")

    private fun userDir(context: Context) = File(context.filesDir, "plugins")

    private fun isModule(file: String) = file.startsWith("harper-") && file.endsWith(".wasm")

    /** The languages of the modules in [dir]. */
    private fun modules(dir: File): List<String> =
        dir.list().orEmpty().filter(::isModule).map { it.removePrefix("harper-").removeSuffix(".wasm") }.sorted()

    private fun settings(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    /** Unpacks the bundled languages once per installed version and starts the native half. Slow the first time. */
    @Synchronized
    fun start(context: Context): Boolean {
        ready?.let { return it }
        val started = try {
            unpackBundled(context)
            userDir(context).mkdirs()
            HarperNative.init(
                bundledDir(context).path,
                userDir(context).path,
                // Not codeCacheDir: Android empties it with every update, and compiling takes 10 s.
                File(context.noBackupFilesDir, "compiled").path,
            )
        } catch (e: Exception) {
            Log.e(TAG, "could not start", e)
            false
        } catch (e: LinkageError) {
            Log.e(TAG, "no native library", e)
            false
        }
        ready = started
        return started
    }

    /** Whatever `harper-<language>.wasm` the app was packed with, which may be none. */
    private fun unpackBundled(context: Context) {
        val stamp = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
        val packed = context.assets.list("").orEmpty().filter(::isModule)
        val dir = bundledDir(context)
        if (settings(context).getLong("unpacked", 0) == stamp && packed.all { File(dir, it).exists() }) return
        dir.mkdirs()
        for (name in packed) {
            val part = File(dir, "$name.part")
            context.assets.open(name).use { from -> part.outputStream().use { from.copyTo(it) } }
            check(part.renameTo(File(dir, name)))
        }
        dir.listFiles().orEmpty().filter { it.name !in packed }.forEach { it.delete() }
        val edit = settings(context).edit().putLong("unpacked", stamp)
        // The language chosen in the settings may have been in the previous version only.
        if (language(context) !in installed(context) + AUTO) edit.putString("language", AUTO)
        edit.commit()
    }

    private fun installed(context: Context): Set<String> =
        setOf("en") + modules(bundledDir(context)) + modules(userDir(context))

    fun language(context: Context): String = settings(context).getString("language", AUTO) ?: AUTO

    fun setLanguage(context: Context, id: String) {
        settings(context).edit().putString("language", id).apply()
        EnglishProcess.planLetGo()
    }

    /** The language of a text too short to tell: the keyboard's, the phone's, else the bundled one or English. */
    fun fallback(context: Context, sessionLocale: String?): String {
        val known = installed(context)
        val phone = LocaleList.getDefault()
        val wanted = listOf(sessionLocale?.take(2)) + List(phone.size()) { phone[it].language }
        return wanted.firstOrNull { it in known } ?: modules(bundledDir(context)).firstOrNull() ?: "en"
    }

    /**
     * The language that stays in memory: the one chosen in the settings, else the phone's, because
     * most texts will be in it. The others go when they have not been needed for a while.
     */
    fun home(context: Context): String = language(context).takeIf { it != AUTO } ?: fallback(context, null)

    private val main = Handler(Looper.getMainLooper())
    private var letGoPlanned = false

    @Synchronized
    private fun planLetGo(context: Context) {
        if (letGoPlanned) return
        letGoPlanned = true
        main.postDelayed({
            // Not on the main thread: it may have to wait for a check.
            thread {
                val left = HarperNative.letGo(home(context), KEEP_MS)
                synchronized(this) { letGoPlanned = false }
                if (left > 0) planLetGo(context)
            }
        }, KEEP_MS.toLong())
    }

    /** The languages last recognized in a text, for the settings screen. The text itself is never kept. */
    fun recognized(context: Context): List<String> =
        settings(context).getString(RECOGNIZED, null)?.split(" ") ?: emptyList()

    private fun remember(context: Context, languages: List<String>) {
        val now = languages.joinToString(" ")
        val settings = settings(context)
        if (settings.getString(RECOGNIZED, null) != now) settings.edit().putString(RECOGNIZED, now).apply()
    }

    /** Calls [changed] on the main thread until the result is unregistered. Android holds it only weakly. */
    fun onRecognized(context: Context, changed: () -> Unit): SharedPreferences.OnSharedPreferenceChangeListener {
        val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, key -> if (key == RECOGNIZED) changed() }
        settings(context).registerOnSharedPreferenceChangeListener(listener)
        return listener
    }

    fun unregister(context: Context, listener: SharedPreferences.OnSharedPreferenceChangeListener) =
        settings(context).unregisterOnSharedPreferenceChangeListener(listener)

    /**
     * The language the text ends in (null for a text without words, or in a language that is not
     * installed) and the problems found, or null when the checker failed. English sentences are
     * checked in their own process, the others here; those in a missing language nowhere.
     */
    fun check(
        context: Context,
        text: String,
        configured: String,
        fallback: String,
        previous: String?,
        userWords: String,
        limit: Int,
    ): Pair<String?, List<Problem>>? {
        val answer = HarperNative.check(text, configured, fallback, previous, userWords, limit) ?: return null
        planLetGo(context)
        val json = JSONObject(answer)
        val found = problems(json.getJSONArray("problems"), 0).toMutableList()
        val stretches = json.getJSONArray("stretches")
        val known = List(stretches.length()) { stretches.getJSONObject(it) }.filterNot { it.getBoolean("unexplained") }
        val languages = known.map { stretch ->
            val language = stretch.getString("language")
            if (language == "en") {
                val start = stretch.getInt("start")
                val part = text.substring(start, start + stretch.getInt("length"))
                EnglishProcess.check(context, part, userWords, limit)?.let { found += problems(JSONArray(it), start) }
            }
            language
        }
        if (configured == AUTO && languages.isNotEmpty()) remember(context, languages.distinct())
        return languages.lastOrNull() to found.sortedBy { it.start }
    }

    /** [offset] is where the checked piece begins in the text. */
    private fun problems(json: JSONArray, offset: Int): List<Problem> = List(json.length()) { i ->
        val p = json.getJSONObject(i)
        val r = p.getJSONArray("replacements")
        Problem(
            offset + p.getInt("start"), p.getInt("length"), p.getBoolean("spelling"), List(r.length()) { r.getString(it) },
        )
    }

    private fun language(json: JSONObject) =
        Language(json.getString("id"), json.getString("name"), json.getString("version"), json.getString("origin"))

    fun languages(): List<Language> {
        val all = JSONArray(HarperNative.languages() ?: return emptyList())
        return List(all.length()) { language(all.getJSONObject(it)) }
    }

    /** Copies a picked file in, but only once the checker has loaded it and knows its language. */
    fun add(context: Context, uri: Uri): Result<Language> = runCatching {
        val part = File(context.cacheDir, "candidate.wasm")
        try {
            val input = checkNotNull(context.contentResolver.openInputStream(uri))
            input.use { from -> part.outputStream().use { from.copyTo(it) } }
            val answer = JSONObject(checkNotNull(HarperNative.inspect(part.path)))
            if (!answer.has("Ok")) error(answer.optString("Err"))
            val language = language(answer.getJSONObject("Ok"))
            // Not a rename: cacheDir may be another file system.
            val target = File(userDir(context), "harper-${language.id}.wasm")
            val fresh = File(userDir(context), "harper-${language.id}.part")
            part.copyTo(fresh, overwrite = true)
            check(fresh.renameTo(target))
            language
        } finally {
            part.delete()
        }
    }

    fun remove(context: Context, id: String) {
        File(userDir(context), "harper-$id.wasm").delete()
        // A bundled module of the same language is used again.
        if (language(context) !in installed(context) + AUTO) setLanguage(context, AUTO)
    }
}
