package sk.spell.harper

import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Binder
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Parcel
import android.os.Process
import android.os.RemoteException
import android.util.Log
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * English, in a process of its own (see the manifest). Its dictionary takes about 190 MB and
 * cannot be unloaded, so the process ends when English has not been needed for a while, unless it
 * is the language that stays in memory ([Engine.home]). The spell checker itself must not end: the
 * text fields that are open would stay without it.
 */
class EnglishService : Service() {
    private val binder = object : Binder() {
        override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
            if (code != CHECK) return super.onTransact(code, data, reply, flags)
            val answer = HarperNative.checkEnglish(data.readString() ?: "", data.readString() ?: "", data.readInt())
            reply?.writeString(answer)
            return true
        }
    }

    override fun onCreate() {
        super.onCreate()
        val none = File(noBackupFilesDir, "none").path
        HarperNative.init(none, none, none)
    }

    override fun onBind(intent: Intent): IBinder = binder

    override fun onDestroy() {
        super.onDestroy()
        Process.killProcess(Process.myPid())
    }

    companion object {
        const val CHECK = IBinder.FIRST_CALL_TRANSACTION
    }
}

/** The other end: starts the English process when a text needs it, lets it go when none does. */
internal object EnglishProcess {
    private const val WAIT_S = 10L

    private val main = Handler(Looper.getMainLooper())
    private var connection: Connection? = null

    private class Connection(val context: Context) : ServiceConnection {
        val connected = CountDownLatch(1)

        @Volatile var binder: IBinder? = null

        override fun onServiceConnected(name: ComponentName, service: IBinder) {
            binder = service
            connected.countDown()
        }

        /** The process died; Android starts it again and calls [onServiceConnected]. */
        override fun onServiceDisconnected(name: ComponentName) {
            binder = null
        }
    }

    private val letGo = Runnable {
        synchronized(this) {
            val old = connection
            if (old != null && Engine.home(old.context) != "en") {
                old.context.unbindService(old)
                connection = null
            }
        }
    }

    fun planLetGo() {
        main.removeCallbacks(letGo)
        main.postDelayed(letGo, Engine.KEEP_MS.toLong())
    }

    @Synchronized
    private fun connect(context: Context): Connection? {
        planLetGo()
        connection?.let { return it }
        val fresh = Connection(context)
        val intent = Intent(context, EnglishService::class.java)
        if (!context.bindService(intent, fresh, Context.BIND_AUTO_CREATE)) {
            context.unbindService(fresh)
            return null
        }
        connection = fresh
        return fresh
    }

    /** Waits for the English process, so never on the main thread. Null when it did not answer. */
    fun check(context: Context, text: String, userWords: String, limit: Int): String? {
        val connection = connect(context) ?: return null
        connection.connected.await(WAIT_S, TimeUnit.SECONDS)
        val binder = connection.binder ?: return null
        val data = Parcel.obtain()
        val reply = Parcel.obtain()
        return try {
            data.writeString(text)
            data.writeString(userWords)
            data.writeInt(limit)
            binder.transact(EnglishService.CHECK, data, reply, 0)
            reply.readString()
        } catch (e: RemoteException) {
            Log.w("Harper", "the English process is gone", e)
            null
        } finally {
            data.recycle()
            reply.recycle()
        }
    }
}
