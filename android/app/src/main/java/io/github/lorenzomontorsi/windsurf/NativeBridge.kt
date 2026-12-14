package io.github.lorenzomontorsi.windsurf

/** JNI entry points of libwindsurf_core.so (native/crates/windsurf-core). */
object NativeBridge {
    init {
        System.loadLibrary("windsurf_core")
    }

    fun interface ProgressListener {
        /** Compressed bytes read so far. Called on the extracting thread. */
        fun onProgress(bytes: Long)
    }

    /** What [probeFile] found. Values match `probe::FileKind`. */
    enum class FileKind(val code: Int) {
        UNKNOWN(0), PE_I386(1), PE_X86_64(2), PE_ARM64(3), PE_OTHER(4), DOS(5), MSI(10);

        val isProgram get() = this == PE_I386 || this == PE_X86_64 || this == PE_ARM64 || this == PE_OTHER

        companion object {
            fun of(code: Int) = entries.firstOrNull { it.code == code } ?: UNKNOWN
        }
    }

    /**
     * Unpacks a `.tar.zst` read from [fd] (from [offset], [length] bytes, or to the end if -1)
     * into [dest]. Takes ownership of [fd]. Returns null on success, else an error message.
     */
    @JvmStatic external fun extractRuntime(fd: Int, offset: Long, length: Long, dest: String, listener: ProgressListener?): String?

    /** Takes ownership of [fd]. Returns a [FileKind] code. */
    @JvmStatic external fun probeFile(fd: Int): Int

    @JvmStatic external fun padOpen(path: String): Boolean

    @JvmStatic external fun padSet(index: Int, connected: Boolean, buttons: Int, lt: Int, rt: Int, lx: Int, ly: Int, rx: Int, ry: Int)

    /** (low motor << 16) | high motor, each 0..65535. */
    @JvmStatic external fun padRumble(index: Int): Int
}
