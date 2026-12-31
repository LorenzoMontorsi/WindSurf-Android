import java.net.URI
import java.security.MessageDigest
import java.util.zip.ZipFile

plugins {
    id("com.android.library")
}

android {
    namespace = "io.github.lorenzomontorsi.windsurf.ps3"
    compileSdk = 36

    defaultConfig {
        minSdk = 28
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") {
            jniLibs.directories.add(layout.buildDirectory.dir("ps3-core/jniLibs").get().asFile.path)
        }
    }
}

dependencies {
    implementation("androidx.annotation:annotation:1.9.1")
    implementation("androidx.core:core-ktx:1.17.0")
}

// ------------------------------------------------------------------ ARMSX3 PS3 core (.so)
// Official GPL-2.0 release of ARMSX2/ARMSX3 (upstream RPCS3 Android ARM64 port).
// Set PS3_CORE_DIR to a directory containing libarmsx3-core.so and libarmsx3-jni.so
// to use locally source-built libraries instead of fetching the pinned official release.

val armsx3Version = "1.10.5"
val armsx3ApkUrl =
    "https://github.com/ARMSX2/ARMSX3/releases/download/$armsx3Version/ARMSX3-$armsx3Version-a11-armv8.2-sdk29.apk"
val armsx3ApkSha256 = "c77ffc5602ab0a76e0b923a4caed3188bb6dae879d77841b06d258449c26badf"
val expectedLibs = mapOf(
    "libarmsx3-core.so" to "440d0a565ae8569d17b4d889511e48ccca6e1c232be97760feb64260fb5894c3",
    "libarmsx3-jni.so" to "1d32a78a7c20b31f1db236fc3141c3955f8071ca13dcb721398837086713e50b",
)

fun sha256Hex(file: File): String {
    val md = MessageDigest.getInstance("SHA-256")
    file.inputStream().use { input ->
        val buf = ByteArray(64 * 1024)
        while (true) {
            val n = input.read(buf)
            if (n <= 0) break
            md.update(buf, 0, n)
        }
    }
    return md.digest().joinToString("") { "%02x".format(it) }
}

val fetchPs3Core by tasks.registering {
    description = "Fetches and verifies ARMSX3 $armsx3Version arm64-v8a native libraries (or copies from PS3_CORE_DIR)"
    val outDir = layout.buildDirectory.dir("ps3-core/jniLibs/arm64-v8a")
    val cacheDir = layout.buildDirectory.dir("ps3-core-cache")
    outputs.dir(outDir)

    doLast {
        val targetDir = outDir.get().asFile
        targetDir.mkdirs()

        val localDir = System.getenv("PS3_CORE_DIR")?.takeIf { it.isNotBlank() }?.let(::File)
        if (localDir != null) {
            for (name in expectedLibs.keys) {
                val src = File(localDir, name)
                require(src.isFile) { "PS3_CORE_DIR is set but missing ${src.absolutePath}" }
                src.copyTo(File(targetDir, name), overwrite = true)
            }
            logger.lifecycle("Using local PS3 core libraries from ${localDir.absolutePath}")
            return@doLast
        }

        val allPresentAndValid = expectedLibs.all { (name, sha) ->
            val f = File(targetDir, name)
            f.isFile && sha256Hex(f) == sha
        }
        if (allPresentAndValid) return@doLast

        val cache = cacheDir.get().asFile
        cache.mkdirs()
        val cachedApk = File(cache, "ARMSX3-$armsx3Version-a11-armv8.2-sdk29.apk")
        if (!cachedApk.isFile || sha256Hex(cachedApk) != armsx3ApkSha256) {
            val tmpApk = File("/tmp/armsx3-$armsx3Version.apk")
            if (tmpApk.isFile && sha256Hex(tmpApk) == armsx3ApkSha256) {
                tmpApk.copyTo(cachedApk, overwrite = true)
            } else {
                logger.lifecycle("Downloading ARMSX3 $armsx3Version official GPL-2.0 release APK...")
                URI(armsx3ApkUrl).toURL().openStream().use { input ->
                    cachedApk.outputStream().use { output -> input.copyTo(output) }
                }
                val got = sha256Hex(cachedApk)
                require(got == armsx3ApkSha256) {
                    "SHA-256 mismatch for ARMSX3 APK: expected $armsx3ApkSha256, got $got"
                }
            }
        }

        ZipFile(cachedApk).use { zip ->
            for ((name, expectedSha) in expectedLibs) {
                val entry = requireNotNull(zip.getEntry("lib/arm64-v8a/$name")) {
                    "Missing lib/arm64-v8a/$name in ARMSX3 APK"
                }
                val dest = File(targetDir, name)
                zip.getInputStream(entry).use { input ->
                    dest.outputStream().use { output -> input.copyTo(output) }
                }
                val got = sha256Hex(dest)
                require(got == expectedSha) {
                    "SHA-256 mismatch for $name: expected $expectedSha, got $got"
                }
            }
        }
    }
}

tasks.named("preBuild") { dependsOn(fetchPs3Core) }
