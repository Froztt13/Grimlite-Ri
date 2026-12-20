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

val officialSigningSha256 = (
    System.getenv("OFFICIAL_SIGNING_SHA256")
        ?: (project.findProperty("officialSigningSha256") as? String)
        ?: ""
).replace(":", "").trim().uppercase()

android {
    namespace = "com.grimlite.ri"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    buildFeatures {
        buildConfig = true
    }

    defaultConfig {
        applicationId = "com.grimlite.ri"
        minSdk = 26
        targetSdk = 36
        versionCode = 11
        versionName = "0.7.0"
        buildConfigField("String", "OFFICIAL_SIGNING_SHA256", "\"$officialSigningSha256\"")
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
}

abstract class GenerateLicenseAssetsTask : DefaultTask() {
    @get:InputFile
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val gplLicense: RegularFileProperty

    @get:InputFile
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val thirdPartyNotices: RegularFileProperty

    @get:InputFile
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val ruffleLicense: RegularFileProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val licensesDir = outputDir.get().asFile.resolve("licenses")
        licensesDir.mkdirs()
        gplLicense.get().asFile.copyTo(licensesDir.resolve("LICENSE"), overwrite = true)
        thirdPartyNotices.get().asFile.copyTo(
            licensesDir.resolve("THIRD-PARTY-NOTICES.md"),
            overwrite = true,
        )
        ruffleLicense.get().asFile.copyTo(
            licensesDir.resolve("RUFFLE-LICENSE.md"),
            overwrite = true,
        )
    }
}

androidComponents {
    val repoRoot = rootProject.projectDir.parentFile
    onVariants { variant ->
        val taskName = "generate${variant.name.replaceFirstChar(Char::uppercase)}LicenseAssets"
        val taskProvider = tasks.register<GenerateLicenseAssetsTask>(taskName) {
            gplLicense.set(repoRoot.resolve("LICENSE"))
            thirdPartyNotices.set(repoRoot.resolve("THIRD-PARTY-NOTICES.md"))
            ruffleLicense.set(repoRoot.resolve("ruffle/LICENSE.md"))
        }
        variant.sources.assets?.addGeneratedSourceDirectory(
            taskProvider,
            GenerateLicenseAssetsTask::outputDir,
        )
    }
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
