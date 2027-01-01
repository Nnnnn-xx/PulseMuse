import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Release signing is read from environment variables or a gitignored
// android/keystore.properties file. Without either, release builds fail;
// debug builds still use the debug key.
val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties().apply {
    if (keystorePropertiesFile.isFile) {
        keystorePropertiesFile.inputStream().use { load(it) }
    }
}

fun releaseSigningValue(envName: String, propertyName: String): String? =
    System.getenv(envName)?.takeIf { it.isNotBlank() }
        ?: keystoreProperties.getProperty(propertyName)?.takeIf { it.isNotBlank() }

val releaseStoreFile = releaseSigningValue("PULSEMUSE_KEYSTORE_FILE", "storeFile")
val releaseStorePassword = releaseSigningValue("PULSEMUSE_KEYSTORE_PASSWORD", "storePassword")
val releaseKeyAlias = releaseSigningValue("PULSEMUSE_KEY_ALIAS", "keyAlias")
val releaseKeyPassword = releaseSigningValue("PULSEMUSE_KEY_PASSWORD", "keyPassword")
val releaseSigningValues = listOf(
    releaseStoreFile,
    releaseStorePassword,
    releaseKeyAlias,
    releaseKeyPassword,
)
val hasReleaseSigning = releaseSigningValues.all { it != null }
if (releaseSigningValues.any { it != null } && !hasReleaseSigning) {
    throw GradleException(
        "Incomplete release signing configuration. Set all of PULSEMUSE_KEYSTORE_FILE, " +
            "PULSEMUSE_KEYSTORE_PASSWORD, PULSEMUSE_KEY_ALIAS, PULSEMUSE_KEY_PASSWORD " +
            "or storeFile/storePassword/keyAlias/keyPassword in android/keystore.properties.",
    )
}
val buildingRelease = gradle.startParameter.taskNames.any { raw ->
    val task = raw.substringAfterLast(':')
    task in setOf(
        "assemble",
        "assembleRelease",
        "bundle",
        "bundleRelease",
        "signReleaseBundle",
        "installRelease",
        "packageRelease",
    )
}
if (buildingRelease && !hasReleaseSigning) {
    throw GradleException(
        "Release build requires signing configuration. Set PULSEMUSE_KEYSTORE_FILE, " +
            "PULSEMUSE_KEYSTORE_PASSWORD, PULSEMUSE_KEY_ALIAS, PULSEMUSE_KEY_PASSWORD " +
            "or provide android/keystore.properties; refusing to fall back to the debug key.",
    )
}

android {
    namespace = "com.pulsemuse.android"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.pulsemuse.android"
        minSdk = 29
        targetSdk = 35
        versionCode = 7

        versionName = "1.3.2"

        ndk {
            abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64")
        }
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = rootProject.file(releaseStoreFile!!)
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    testOptions {
        unitTests {
            isIncludeAndroidResources = true
        }
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.02.01"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended:1.7.8")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.core:core-ktx:1.18.0")
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    implementation("org.rustls:rustls-platform-verifier:0.2.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
    testImplementation(platform("androidx.compose:compose-bom:2026.02.01"))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
