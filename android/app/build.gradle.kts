import org.gradle.internal.os.OperatingSystem

plugins {
    id("com.android.application")
}

// The runtime archive goes in src/main/assets/runtime/ (see runtime/build-runtime.sh and
// scripts/build-apk.sh). Without it the app downloads the runtime on first start.
val appVersion = "0.5.0"
fun runtimeUrl(gpu: String): String = providers.gradleProperty("windsurf.runtimeUrl").orElse(
    "https://github.com/LorenzoMontorsi/WindSurf-Android/releases/download/v$appVersion-$gpu/windsurf-runtime-arm64-$gpu.tar.zst",
).get()

android {
    namespace = "io.github.lorenzomontorsi.windsurf"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "io.github.lorenzomontorsi.windsurf"
        minSdk = 28
        // Wine executes its loader and wineserver from the app's files directory, which
        // Android forbids for apps targeting API 29+. Same choice as Termux and Winlator.
        @Suppress("ExpiredTargetSdkVersion")
        targetSdk = 28
        versionCode = 9
        versionName = appVersion
        ndk { abiFilters += "arm64-v8a" }
    }

    // One build per GPU family: the runtimes differ (Wine patches, DXVK version).
    // Both use the same package, so they replace each other.
    flavorDimensions += "gpu"
    productFlavors {
        for (gpu in listOf("adreno", "mali")) {
            create(gpu) {
                dimension = "gpu"
                versionNameSuffix = "-$gpu"
                buildConfigField("String", "GPU", "\"$gpu\"")
                buildConfigField("String", "RUNTIME_URL", "\"${runtimeUrl(gpu)}\"")
            }
        }
    }

    buildFeatures { buildConfig = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    androidResources {
        // read in place with openFd(): must stay uncompressed in the APK
        noCompress += "zst"
    }

    packaging {
        jniLibs { useLegacyPackaging = true }
    }

    signingConfigs {
        // Release signing from environment variables (CI); falls back to the debug key.
        create("release") {
            val ks = System.getenv("WINDSURF_KEYSTORE")
            if (ks != null) {
                storeFile = file(ks)
                storePassword = System.getenv("WINDSURF_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("WINDSURF_KEY_ALIAS")
                keyPassword = System.getenv("WINDSURF_KEY_PASSWORD")
            } else {
                initWith(getByName("debug"))
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
        }
    }

    lint {
        disable += setOf("ExpiredTargetSdkVersion", "OldTargetApi", "ScopedStorage")
        abortOnError = false
    }

    sourceSets {
        getByName("main") {
            jniLibs.directories.add(layout.buildDirectory.dir("rust/jniLibs").get().asFile.path)
        }
    }
}

dependencies {
    implementation(project(":ps3"))
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.preference:preference-ktx:1.2.1")
    implementation("androidx.core:core-ktx:1.17.0")
}

// ------------------------------------------------------------------ Rust (libwindsurf_core.so)

val nativeDir = rootProject.file("../native")
val rustOut = layout.buildDirectory.dir("rust")

val cargoBuild by tasks.registering(Exec::class) {
    description = "Builds libwindsurf_core.so with cargo for arm64-v8a"
    val ndkDir = androidComponents.sdkComponents.ndkDirectory
    val targetDir = rustOut.map { it.dir("target") }
    inputs.dir(nativeDir.resolve("crates"))
    inputs.file(nativeDir.resolve("Cargo.toml"))
    outputs.dir(targetDir)
    workingDir = nativeDir
    commandLine("cargo", "build", "--release", "-p", "windsurf-core", "--target", "aarch64-linux-android")
    doFirst {
        val os = OperatingSystem.current()
        val host = when {
            os.isWindows -> "windows-x86_64"
            os.isMacOsX -> "darwin-x86_64"
            else -> "linux-x86_64"
        }
        val bin = ndkDir.get().asFile.resolve("toolchains/llvm/prebuilt/$host/bin")
        val clang = bin.resolve("aarch64-linux-android28-clang" + if (os.isWindows) ".cmd" else "")
        environment("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", clang.path)
        environment("AR_aarch64_linux_android", bin.resolve("llvm-ar").path)
        environment("CARGO_TARGET_DIR", targetDir.get().asFile.path)
    }
}

val copyRustLib by tasks.registering(Copy::class) {
    dependsOn(cargoBuild)
    from(rustOut.map { it.file("target/aarch64-linux-android/release/libwindsurf_core.so") })
    into(rustOut.map { it.dir("jniLibs/arm64-v8a") })
}

tasks.named("preBuild") { dependsOn(copyRustLib) }
