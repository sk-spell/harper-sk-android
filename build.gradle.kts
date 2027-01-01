plugins { id("com.android.application") version "9.5.3" }

android {
    namespace = "sk.spell.harper"
    compileSdk = 36
    buildToolsVersion = "36.1.0"
    ndkVersion = "29.0.14206865"
    defaultConfig {
        minSdk = 26
        targetSdk = 36
        versionCode = 10
        versionName = "0.3.0-preview"
        ndk { abiFilters += "arm64-v8a" }
    }
    // The same app and native library, with other languages inside. Whatever `harper-<language>.wasm`
    // is in the assets of a flavour is its bundled language; nothing in the code names one.
    flavorDimensions += "languages"
    productFlavors {
        create("slovak") {
            dimension = "languages"
            // For good: another id is another app. (The domain spell.sk is not ours, hence not the namespace.)
            applicationId = "io.github.sk_spell.harper"
        }
        // English only, every other language is added from a file. The id is for good as well.
        create("neutral") {
            dimension = "languages"
            applicationId = "io.github.sk_spell.harper_modules"
        }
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

// Without the module the app would be built all the same, only without Slovak.
tasks.configureEach {
    if (name.startsWith("mergeSlovak") && name.endsWith("Assets")) {
        val module = layout.projectDirectory.file("src/slovak/assets/harper-sk.wasm").asFile
        doFirst { check(module.exists()) { "$module is missing, run scripts/native.sh slovak first" } }
    }
}
