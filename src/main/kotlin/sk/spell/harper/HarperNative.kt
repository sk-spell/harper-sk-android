package sk.spell.harper

/** The Rust half (`native/src/jni_api.rs`). Every answer is JSON or null; none of it throws. */
internal object HarperNative {
    init {
        System.loadLibrary("harper_android")
    }

    @JvmStatic external fun init(bundled: String, user: String, cache: String): Boolean

    /** English is not checked here: for the stretches that are `en`, ask [checkEnglish] in its own process. */
    @JvmStatic external fun check(
        text: String,
        configured: String,
        fallback: String,
        previous: String?,
        userWords: String,
        limit: Int,
    ): String?

    @JvmStatic external fun checkEnglish(text: String, userWords: String, limit: Int): String?

    /** Forgets the plugins not used for [idleMs], except [home]; how many others are still in memory. */
    @JvmStatic external fun letGo(home: String, idleMs: Int): Int

    @JvmStatic external fun languages(): String?

    @JvmStatic external fun inspect(path: String): String?
}
