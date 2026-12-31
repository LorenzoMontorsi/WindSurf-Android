package com.armsx3.core

import androidx.annotation.Keep
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * JNI callback receiver for libarmsx3-core.so progress events (firmware install, PKG install, etc.).
 */
@Keep
object ProgressRepository {
    fun interface Listener {
        fun onProgress(value: Long, max: Long, message: String?)
    }

    private data class Channel(
        val listener: Listener,
        val cancelled: AtomicBoolean = AtomicBoolean(false),
    )

    private val nextId = AtomicLong(1L)
    private val channels = ConcurrentHashMap<Long, Channel>()

    fun create(listener: Listener): Long {
        val id = nextId.getAndIncrement()
        channels[id] = Channel(listener)
        return id
    }

    fun cancel(progressId: Long) {
        channels[progressId]?.cancelled?.set(true)
    }

    fun remove(progressId: Long) {
        channels.remove(progressId)
    }

    @Keep
    @JvmStatic
    fun onProgressEvent(progressId: Long, value: Long, max: Long, message: String?): Boolean {
        val ch = channels[progressId] ?: return true
        ch.listener.onProgress(value, max, message)
        return !ch.cancelled.get()
    }
}
