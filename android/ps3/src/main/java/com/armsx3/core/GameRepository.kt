package com.armsx3.core

import androidx.annotation.Keep
import java.util.concurrent.CopyOnWriteArrayList

@Keep
data class GameInfo(
    val path: String,
    val name: String,
    val iconPath: String,
    val flags: Int,
)

/**
 * JNI callback receiver for libarmsx3-core.so game scanning.
 */
@Keep
object GameRepository {
    private val discovered = CopyOnWriteArrayList<GameInfo>()

    fun snapshot(): List<GameInfo> = discovered.toList()

    fun clear() {
        discovered.clear()
    }

    @Keep
    @JvmStatic
    fun add(games: Array<GameInfo>, progressId: Long) {
        discovered.addAll(games)
    }
}
