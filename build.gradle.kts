plugins { id("com.android.application") version "9.5.3" }

android {
    namespace = "sk.spell.harper"
    compileSdk = 36
    buildToolsVersion = "36.1.0"
    ndkVersion = "29.0.14206865"
    defaultConfig {
        // For good: another id is another app. (The domain spell.sk is not ours, hence not the namespace.)
        applicationId = "io.github.sk_spell.harper"
        minSdk = 26
        targetSdk = 36
        versionCode = 9
        versionName = "0.2.1-preview"
        ndk { abiFilters += "arm64-v8a" }
    }
    buildTypes {
        release {
            isMinifyEnabled = false
            // Not signed here: `build.sh` signs with the debug key for trying it out, `sign.sh` with the
            // release key. F-Droid compares its own unsigned build with the published one.
            vcsInfo.include = false
        }
    }
    // No list of dependencies encrypted for Google in the APK.
    dependenciesInfo { includeInApk = false; includeInBundle = false }
    // The library is mapped straight from the APK, not copied out of it.
    packaging { jniLibs.useLegacyPackaging = false }
}
