import java.io.FileInputStream
import java.util.Properties

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Opt-in build flags (usable with `flutter build` via ORG_GRADLE_PROJECT_<name>=true):
//   ORG_GRADLE_PROJECT_peerboltAllFilesAccess=true  -> legacy MANAGE_EXTERNAL_STORAGE build
//   ORG_GRADLE_PROJECT_requireReleaseSigning=true   -> fail fast if key.properties is absent
val allFilesAccessEnabled =
    project.findProperty("peerboltAllFilesAccess")?.toString()?.equals("true", ignoreCase = true) == true
val requireReleaseSigning =
    project.findProperty("requireReleaseSigning")?.toString()?.equals("true", ignoreCase = true) == true

val keystorePropertiesFile = rootProject.file("key.properties")
val keystoreProperties = Properties()
val hasReleaseKeystore = keystorePropertiesFile.exists()
if (hasReleaseKeystore) {
    FileInputStream(keystorePropertiesFile).use { keystoreProperties.load(it) }
}
if (requireReleaseSigning && !hasReleaseKeystore) {
    throw GradleException(
        "requireReleaseSigning=true was set, but ${keystorePropertiesFile.absolutePath} was not found."
    )
}

android {
    namespace = "in.premansh.peerbolt"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        buildConfig = true
    }

    defaultConfig {
        applicationId = "in.premansh.peerbolt"
        minSdk = 26
        targetSdk = 36
        versionCode = flutter.versionCode
        versionName = flutter.versionName
        buildConfigField("boolean", "ALL_FILES_ACCESS_ENABLED", allFilesAccessEnabled.toString())
    }

    if (allFilesAccessEnabled) {
        val baseManifest = file("src/main/AndroidManifest.xml")
        val derivedDir = layout.buildDirectory.dir("generated/allFilesManifest").get().asFile
        derivedDir.mkdirs()
        val derivedManifest = derivedDir.resolve("AndroidManifest.xml")
        val injected = baseManifest.readText()
            .replace(
                "    <application",
                """    <uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE"
                     tools:ignore="ScopedStorage"/>

    <application""",
            )
            .replace(
                """        android:icon="@mipmap/ic_launcher">""",
                """        android:icon="@mipmap/ic_launcher"
        android:requestLegacyExternalStorage="true">""",
            )
        derivedManifest.writeText(injected)
        sourceSets {
            getByName("main") {
                manifest.srcFile(derivedManifest)
            }
        }
    }

    signingConfigs {
        if (hasReleaseKeystore) {
            create("release") {
                val storePath = keystoreProperties.getProperty("storeFile")?.trim().orEmpty()
                require(storePath.isNotEmpty()) { "key.properties is missing storeFile" }
                storeFile = rootProject.file(storePath)
                storePassword = keystoreProperties.getProperty("storePassword")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            ndk {
                abiFilters.clear()
                abiFilters.addAll(listOf("arm64-v8a"))
            }
            signingConfig = if (hasReleaseKeystore) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

val cameraxVersion = "1.6.2"

dependencies {
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.8.1")
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    // Pure-FOSS (Apache-2.0) QR scanner stack: Jetpack CameraX + ZXing Core
    implementation("androidx.camera:camera-core:$cameraxVersion")
    implementation("androidx.camera:camera-camera2:$cameraxVersion")
    implementation("androidx.camera:camera-lifecycle:$cameraxVersion")
    implementation("androidx.camera:camera-view:$cameraxVersion")
    implementation("com.google.zxing:core:3.5.4")
    testImplementation("junit:junit:4.13.2")
}
