package sk.spell.harper

import android.database.ContentObserver
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.UserDictionary
import android.service.textservice.SpellCheckerService
import android.text.SpannedString
import android.text.style.SuggestionSpan
import android.util.Log
import android.view.textservice.SentenceSuggestionsInfo
import android.view.textservice.SuggestionsInfo
import android.view.textservice.TextInfo

/** Harper as the phone's spell checker. Android calls the sessions on background threads. */
class HarperService : SpellCheckerService() {
    @Volatile private var userWords: String? = null

    private val dictionaryChanged = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) {
            userWords = null
        }
    }

    override fun onCreate() {
        super.onCreate()
        try {
            contentResolver.registerContentObserver(UserDictionary.Words.CONTENT_URI, true, dictionaryChanged)
        } catch (e: SecurityException) {
            Log.w(TAG, "no user dictionary", e)
        }
        // Loading takes a while; begin before the first text comes.
        Thread { Engine.start(applicationContext) }.start()
    }

    override fun onDestroy() {
        contentResolver.unregisterContentObserver(dictionaryChanged)
        super.onDestroy()
    }

    /** The phone's own personal dictionary, where "Add to dictionary" puts words. Android lets the active spell checker read it. */
    private fun words(): String {
        userWords?.let { return it }
        val words = sortedSetOf<String>()
        try {
            contentResolver.query(
                UserDictionary.Words.CONTENT_URI, arrayOf(UserDictionary.Words.WORD), null, null, null,
            )?.use { while (it.moveToNext()) it.getString(0)?.trim()?.takeIf(String::isNotEmpty)?.let(words::add) }
        } catch (e: RuntimeException) {
            Log.w(TAG, "no user dictionary", e)
        }
        return words.joinToString("\n").also { userWords = it }
    }

    override fun createSession(): Session = HarperSession()

    private inner class HarperSession : Session() {
        private var previous: String? = null
        private var grammarShown = true

        /** The pieces of text this session has marked, the latest last. */
        private val marked = LinkedHashSet<String>()

        override fun onCreate() {
            // An app that knows only typos would drop the grammar ones; then they go as typos.
            grammarShown = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
                supportedAttributes and SuggestionsInfo.RESULT_ATTR_LOOKS_LIKE_GRAMMAR_ERROR != 0
        }

        private fun attributes(problem: Engine.Problem): Int {
            val kind = if (!problem.spelling && grammarShown && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                SuggestionsInfo.RESULT_ATTR_LOOKS_LIKE_GRAMMAR_ERROR
            } else {
                SuggestionsInfo.RESULT_ATTR_LOOKS_LIKE_TYPO
            }
            val sure = if (problem.replacements.isEmpty()) 0 else SuggestionsInfo.RESULT_ATTR_HAS_RECOMMENDED_SUGGESTIONS
            return kind or sure
        }

        private fun check(text: String, limit: Int): List<Engine.Problem> {
            if (text.isBlank() || !Engine.start(applicationContext)) return emptyList()
            val (language, problems) = Engine.check(
                applicationContext, text, Engine.language(applicationContext), Engine.fallback(applicationContext, locale),
                previous, words(), limit,
            ) ?: return emptyList()
            previous = language ?: previous
            return problems
        }

        override fun onGetSentenceSuggestionsMultiple(
            textInfos: Array<out TextInfo>,
            suggestionsLimit: Int,
        ): Array<SentenceSuggestionsInfo> = Array(textInfos.size) { i ->
            val info = textInfos[i]
            val problems = check(info.text, suggestionsLimit)
            val cleared = noLongerWrong(info, problems)
            val all = problems.map { Triple(it.start, it.length, SuggestionsInfo(attributes(it), it.replacements.toTypedArray())) } +
                cleared.map { Triple(it.first, it.second, correct()) }
            for ((_, _, answer) in all) answer.setCookieAndSequence(info.cookie, info.sequence)
            SentenceSuggestionsInfo(
                Array(all.size) { all[it].third },
                IntArray(all.size) { all[it].first },
                IntArray(all.size) { all[it].second },
            )
        }

        private fun correct() = SuggestionsInfo(SuggestionsInfo.RESULT_ATTR_IN_THE_DICTIONARY, emptyArray())

        /**
         * The underlines to take away, as (start, length). A text field drops an underline only
         * when told that exactly this piece is correct now: after a comma was typed, the word
         * before it would stay marked. The field sends its underlines along with the text, but not
         * those of an answer that is still on its way: who types on while the English process
         * starts would keep them for good. So everything marked before counts too; to call a piece
         * correct that is not underlined does nothing.
         *
         * Never empty when there is no problem: a field that gets no answer at all for a text
         * goes on waiting for it.
         */
        private fun noLongerWrong(info: TextInfo, problems: List<Engine.Problem>): List<Pair<Int, Int>> {
            val wrong = problems.mapTo(HashSet()) { it.start to it.length }
            val text = SpannedString.valueOf(info.charSequence)
            val underlined = text.getSpans(0, text.length, SuggestionSpan::class.java)
                .filter { it.flags and UNDERLINE != 0 }
                .map { text.getSpanStart(it) to text.getSpanEnd(it) - text.getSpanStart(it) }
            val before = marked.flatMap { piece ->
                generateSequence(text.indexOf(piece)) { text.indexOf(piece, it + 1) }
                    .takeWhile { it >= 0 }
                    .map { it to piece.length }
            }
            for ((start, length) in wrong) {
                val piece = text.substring(start, start + length)
                marked.remove(piece)
                marked.add(piece)
            }
            while (marked.size > MARKED_MAX) marked.remove(marked.first())
            val old = (underlined + before).filter { it.second > 0 && it !in wrong }.distinct()
            return if (old.isEmpty() && problems.isEmpty()) listOf(0 to text.length) else old
        }

        /** The old way, one word at a time; a few apps still use it. */
        override fun onGetSuggestions(textInfo: TextInfo, suggestionsLimit: Int): SuggestionsInfo {
            val problem = check(textInfo.text, suggestionsLimit).firstOrNull { it.spelling }
            return if (problem == null) {
                correct()
            } else {
                SuggestionsInfo(attributes(problem), problem.replacements.toTypedArray())
            }
        }
    }

    private companion object {
        const val TAG = "Harper"
        const val MARKED_MAX = 100
        /** FLAG_GRAMMAR_ERROR came with Android 12; older versions never set it. */
        const val UNDERLINE = SuggestionSpan.FLAG_MISSPELLED or 0x8
    }
}
