// WindSurf Installer: tells which GPU the phone has and installs the matching WindSurf build
// (Adreno or Mali) from the latest GitHub release.
plugins {
    id("com.android.application")
}

android {
    namespace = "io.github.lorenzomontorsi.windsurf.installer"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.lorenzomontorsi.windsurf.installer"
        minSdk = 28
        targetSdk = 35
        versionCode = 1
        versionName = "1.0"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    signingConfigs {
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

    lint { abortOnError = false }
}
