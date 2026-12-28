package sk.spell.harper

import android.app.Activity
import android.app.AlertDialog
import android.widget.ArrayAdapter
import android.widget.ListView
import android.widget.TextView

/** The licence files of the APK (`assets/licenses`): a list of them, then the chosen one. */
internal fun Activity.showLicenses() {
    val names = assets.list("licenses").orEmpty().sortedBy { it != "NOTICE" }.toTypedArray()
    AlertDialog.Builder(this)
        .setTitle(R.string.licenses)
        .setItems(names) { _, i -> showLicense(names[i]) }
        .setNegativeButton(R.string.close, null)
        .show()
}

private fun Activity.showLicense(name: String) {
    // Paragraph by paragraph: half a megabyte in one TextView would freeze the screen.
    val paragraphs = assets.open("licenses/$name").bufferedReader().use { it.readText() }.trim().split("\n\n")
    val list = ListView(this).apply {
        divider = null
        adapter = object : ArrayAdapter<String>(context, android.R.layout.simple_list_item_1, paragraphs) {
            override fun isEnabled(position: Int) = false

            override fun getView(position: Int, old: android.view.View?, parent: android.view.ViewGroup) =
                (super.getView(position, old, parent) as TextView).apply {
                    textSize = 12f
                    minHeight = 0
                }
        }
    }
    AlertDialog.Builder(this).setTitle(name).setView(list).setPositiveButton(R.string.close, null).show()
}
