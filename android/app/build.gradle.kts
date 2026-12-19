import java.util.Properties

plugins {
    id("com.android.application")
}

val keystoreProps = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.isFile) {
        file.inputStream().use { load(it) }
    }
}

val resolvedStoreFile = System.getenv("ANDROID_KEYSTORE_PATH")
    ?.takeIf { it.isNotBlank() }
    ?.let { rootProject.file(it) }
    ?: keystoreProps.getProperty("storeFile")
        ?.takeIf { it.isNotBlank() }
        ?.let { rootProject.file(it) }

val resolvedStorePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
    ?.takeIf { it.isNotBlank() }
    ?: keystoreProps.getProperty("storePassword")?.takeIf { it.isNotBlank() }

val resolvedKeyAlias = System.getenv("ANDROID_KEY_ALIAS")
    ?.takeIf { it.isNotBlank() }
    ?: keystoreProps.getProperty("keyAlias")?.takeIf { it.isNotBlank() }

val resolvedKeyPassword = System.getenv("ANDROID_KEY_PASSWORD")
    ?.takeIf { it.isNotBlank() }
    ?: keystoreProps.getProperty("keyPassword")?.takeIf { it.isNotBlank() }

val hasSharedKeystore = resolvedStoreFile != null
    && resolvedStoreFile.isFile
    && resolvedStorePassword != null
    && resolvedKeyAlias != null
    && resolvedKeyPassword != null

android {
    namespace = "com.grimlite.ri"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.grimlite.ri"
        minSdk = 26
        targetSdk = 36
        versionCode = 10
        versionName = "0.6.0"
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    signingConfigs {
        if (hasSharedKeystore) {
            create("shared") {
                storeFile = resolvedStoreFile
                storePassword = resolvedStorePassword
                keyAlias = resolvedKeyAlias
                keyPassword = resolvedKeyPassword
            }
        }
    }

    val activeSigning = if (hasSharedKeystore) {
        signingConfigs.getByName("shared")
    } else {
        signingConfigs.getByName("debug")
    }

    buildTypes {
        debug {
            signingConfig = activeSigning
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            signingConfig = activeSigning
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }

    sourceSets {
        getByName("main") {
            assets.srcDir(layout.buildDirectory.dir("generated/licenseAssets"))
        }
    }
}

val syncLicenseAssets by tasks.registering(Copy::class) {
    val repoRoot = rootProject.projectDir.parentFile
    into(layout.buildDirectory.dir("generated/licenseAssets/licenses"))
    from(repoRoot.resolve("LICENSE"))
    from(repoRoot.resolve("THIRD-PARTY-NOTICES.md"))
    from(repoRoot.resolve("ruffle/LICENSE.md")) {
        rename { "RUFFLE-LICENSE.md" }
    }
}

tasks.named("preBuild") {
    dependsOn(syncLicenseAssets)
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_11)
    }
}

dependencies {
    implementation("org.rustls:rustls-platform-verifier:0.2.0")
    implementation("androidx.games:games-activity:4.4.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.core:core:1.16.0")
}
