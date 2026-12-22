plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val releaseStoreFile = providers.environmentVariable("ANDROID_KEYSTORE_PATH").orNull
val releaseStorePassword = providers.environmentVariable("ANDROID_KEYSTORE_PASSWORD").orNull
val releaseKeyAlias = providers.environmentVariable("ANDROID_KEY_ALIAS").orNull
val releaseKeyPassword = providers.environmentVariable("ANDROID_KEY_PASSWORD").orNull
val hasReleaseSigning =
    listOf(releaseStoreFile, releaseStorePassword, releaseKeyAlias, releaseKeyPassword).all { !it.isNullOrBlank() }

android {
    namespace = "com.sergiogimenez.crowmd"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.sergiogimenez.crowmd"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = file(checkNotNull(releaseStoreFile))
                storePassword = checkNotNull(releaseStorePassword)
                keyAlias = checkNotNull(releaseKeyAlias)
                keyPassword = checkNotNull(releaseKeyPassword)
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            // Without the keystore variables the APK comes out unsigned.
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].assets.directories.add("../web/dist")
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

// ───────── the web page: npm packages, then web/build.mjs ─────────

val web = layout.projectDirectory.dir("../web")
val repo = layout.projectDirectory.dir("../..")

val webPackages by tasks.registering(Exec::class) {
    description = "Installs the npm packages of the editor page."
    workingDir = web.asFile
    commandLine("npm", "ci", "--no-fund", "--no-audit")
    inputs.files(web.file("package.json"), web.file("package-lock.json"))
    outputs.file(web.file("node_modules/.package-lock.json"))
}

val webPage by tasks.registering(Exec::class) {
    description = "Bundles the editor and the preview into web/dist."
    dependsOn(webPackages)
    workingDir = web.asFile
    commandLine("node", "build.mjs")
    inputs.files(web.file("package-lock.json"), web.file("build.mjs"), web.file("palettes.mjs"))
    inputs.dir(web.dir("src"))
    inputs.dir(web.dir("static"))
    inputs.dir(repo.dir("assets"))
    inputs.file(repo.file("src/palette.rs"))
    outputs.dir(web.dir("dist"))
}

val webTest by tasks.registering(Exec::class) {
    description = "Runs the tests of the editor page."
    group = "verification"
    dependsOn(webPackages)
    workingDir = web.asFile
    commandLine("node", "--test")
}

tasks.named("preBuild") { dependsOn(webPage) }
tasks.matching { it.name == "check" }.configureEach { dependsOn(webTest) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.03.01"))
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.10.0")
    implementation("androidx.webkit:webkit:1.15.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    testImplementation("junit:junit:4.13.2")
}
