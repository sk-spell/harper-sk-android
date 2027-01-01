package sk.spell.harper

import android.app.Activity
import android.content.ComponentName
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.Settings
import android.text.InputType
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.textservice.TextServicesManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import kotlin.concurrent.thread

/** The one screen of the app: is it on, which language, which modules, a place to try it. */
class SettingsActivity : Activity() {
    private lateinit var status: TextView
    private lateinit var languages: RadioGroup
    private lateinit var recognized: TextView
    private var names = emptyMap<String, String>()
    private var listener: SharedPreferences.OnSharedPreferenceChangeListener? = null
    private lateinit var modules: LinearLayout
    private lateinit var add: Button

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    private fun text(content: CharSequence, size: Float = 16f) = TextView(this).apply {
        text = content
        textSize = size
        setPadding(0, dp(6), 0, dp(6))
    }

    private fun heading(id: Int) = text(getString(id), 20f).apply { setPadding(0, dp(24), 0, dp(4)) }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        status = text("")
        languages = RadioGroup(this)
        recognized = text("", 14f)
        modules = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        add = Button(this).apply {
            setText(R.string.add_module)
            isEnabled = false
            setOnClickListener {
                val pick = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                    .putExtra(DocumentsContract.EXTRA_INITIAL_URI, DOWNLOADS)
                @Suppress("DEPRECATION") startActivityForResult(pick, PICK)
            }
        }
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(12), dp(20), dp(24))
            addView(status)
            addView(Button(context).apply {
                setText(R.string.open_system)
                setOnClickListener { openSystemSettings() }
            })
            addView(heading(R.string.heading_try))
            addView(EditText(context).apply {
                setHint(R.string.try_hint)
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                    InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                minLines = 3
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(heading(R.string.heading_language))
            addView(languages)
            addView(recognized)
            addView(heading(R.string.heading_modules))
            addView(modules)
            addView(add)
            addView(heading(R.string.heading_about))
            val version = packageManager.getPackageInfo(packageName, 0).versionName
            addView(text(getString(R.string.about, getString(R.string.app_name), version), 14f))
            addView(text(getString(R.string.privacy), 14f))
            addView(Button(context).apply {
                setText(R.string.licenses)
                setOnClickListener { showLicenses() }
            })
        }
        setContentView(ScrollView(this).apply {
            addView(column)
            // From Android 15 on, windows reach under the system bars and the keyboard.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                setOnApplyWindowInsetsListener { view, insets ->
                    val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                    view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                    WindowInsets.CONSUMED
                }
            }
        })
        reload()
    }

    override fun onResume() {
        super.onResume()
        status.text = getString(if (isOn()) R.string.status_on else R.string.status_off, getString(R.string.app_name))
        listener = Engine.onRecognized(applicationContext) { showRecognized() }
        showRecognized()
    }

    override fun onPause() {
        super.onPause()
        listener?.let { Engine.unregister(applicationContext, it) }
        listener = null
    }

    /** Which language the last text was taken for, from whatever app it came; only if Harper is to tell. */
    private fun showRecognized() {
        val last = Engine.recognized(applicationContext)
        val known = names.isNotEmpty() && last.isNotEmpty() && Engine.language(applicationContext) == Engine.AUTO
        recognized.visibility = if (known) View.VISIBLE else View.GONE
        recognized.text = getString(R.string.recognized, last.joinToString(", ") { names[it] ?: it })
    }

    private fun isOn(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            // No public way to ask before Android 12.
            val chosen = Settings.Secure.getString(contentResolver, "selected_spell_checker")
            val off = Settings.Secure.getString(contentResolver, "spell_checker_enabled") == "0"
            return !off && chosen?.startsWith("$packageName/") == true
        }
        val manager = getSystemService(TextServicesManager::class.java)
        return manager.isSpellCheckerEnabled && manager.currentSpellCheckerInfo?.packageName == packageName
    }

    /** There is no public action for the spell checker page; the languages page leads to it. */
    private fun openSystemSettings() {
        val page = Intent(Intent.ACTION_MAIN)
            .setComponent(ComponentName("com.android.settings", "com.android.settings.Settings\$SpellCheckersSettingsActivity"))
        try {
            startActivity(page)
        } catch (e: RuntimeException) {
            startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
        }
    }

    private fun reload() {
        modules.removeAllViews()
        modules.addView(text(getString(R.string.loading)))
        thread {
            val found = if (Engine.start(applicationContext)) Engine.languages() else emptyList()
            runOnUiThread { if (!isDestroyed) show(found) }
        }
    }

    private fun show(found: List<Engine.Language>) {
        modules.removeAllViews()
        languages.setOnCheckedChangeListener(null)
        languages.removeAllViews()
        if (found.isEmpty()) {
            modules.addView(text(getString(R.string.broken)))
            return
        }
        add.isEnabled = true
        for (l in found) {
            val origin = when (l.origin) {
                "builtin" -> R.string.origin_builtin
                "bundled" -> R.string.origin_bundled
                else -> R.string.origin_user
            }
            modules.addView(text("${l.name} ${l.version}, ${getString(origin)}"))
            if (l.origin == "user") {
                modules.addView(Button(this).apply {
                    text = "${getString(R.string.remove)}: ${l.name}"
                    setOnClickListener {
                        Engine.remove(applicationContext, l.id)
                        reload()
                    }
                })
            }
        }
        val chosen = Engine.language(applicationContext)
        for ((id, name) in listOf(Engine.AUTO to getString(R.string.language_auto)) + found.map { it.id to it.name }) {
            languages.addView(RadioButton(this).apply {
                this.id = View.generateViewId()
                text = name
                tag = id
                isChecked = id == chosen
            })
        }
        languages.setOnCheckedChangeListener { group, viewId ->
            group.findViewById<View>(viewId)?.let { Engine.setLanguage(applicationContext, it.tag as String) }
            showRecognized()
        }
        names = found.associate { it.id to it.name }
        showRecognized()
    }

    @Deprecated("The replacement needs AndroidX")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val uri = data?.data
        if (request != PICK || result != RESULT_OK || uri == null) return
        add.isEnabled = false
        modules.removeAllViews()
        modules.addView(text(getString(R.string.loading)))
        thread {
            val added = Engine.add(applicationContext, uri)
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                val message = added.fold(
                    { getString(R.string.added, it.name, it.version) },
                    { getString(R.string.not_added, it.message ?: "") },
                )
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                reload()
            }
        }
    }

    private companion object {
        const val PICK = 1

        /** Where the file most likely is; the picker opens in "Recent" otherwise. */
        val DOWNLOADS: Uri = DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:Download")
    }
}
