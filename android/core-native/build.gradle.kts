plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "com.read.corerust"
    compileSdk = 35
    ndkVersion = "27.2.12479018"

    defaultConfig {
        minSdk = 26
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }
}

val workspaceDir = rootProject.file("..")
val coreDir = workspaceDir.resolve("core")
val workspaceManifest = workspaceDir.resolve("Cargo.toml")
val workspaceLockfile = workspaceDir.resolve("Cargo.lock")
val coreSourceInputs = fileTree(coreDir) {
    include("src/**", "Cargo.toml", "uniffi.toml", "uniffi-bindgen.rs")
}
val jniLibsDir = layout.buildDirectory.file("rust/jniLibs").get().asFile
val generatedDir = layout.buildDirectory.dir("generated/source/uniffi").get().asFile
val unstrippedLibrary = workspaceDir.resolve("target/aarch64-linux-android/release/libread_core.so")
val hostLibrary = workspaceDir.resolve("target/debug/libread_core.so")

val buildRustCore by tasks.registering(Exec::class) {
    inputs.files(coreSourceInputs, workspaceManifest, workspaceLockfile)
    outputs.dir(jniLibsDir)
    outputs.file(unstrippedLibrary)
    environment("ANDROID_NDK_HOME", "${android.sdkDirectory}/ndk/${android.ndkVersion}")
    commandLine(
        "cargo", "ndk",
        "--target", "aarch64-linux-android",
        "--platform", "26",
        "--output-dir", jniLibsDir.absolutePath,
        "--manifest-path", coreDir.resolve("Cargo.toml").absolutePath,
        "build", "--release",
        "-p", "read-core",
    )
}

val generateUniFFIKotlin by tasks.registering(Exec::class) {
    dependsOn(buildRustCore)
    inputs.files(
        unstrippedLibrary,
        coreDir.resolve("Cargo.toml"),
        coreDir.resolve("uniffi.toml"),
        coreDir.resolve("uniffi-bindgen.rs"),
        workspaceManifest,
        workspaceLockfile,
    )
    outputs.dir(generatedDir)
    commandLine(
        "cargo", "run", "--quiet",
        "--manifest-path", coreDir.resolve("Cargo.toml").absolutePath,
        "-p", "read-core",
        "--features", "cli",
        "--bin", "uniffi-bindgen",
        "--", "generate",
        "--library", unstrippedLibrary.absolutePath,
        "--language", "kotlin",
        "--no-format",
        "--out-dir", generatedDir.absolutePath,
        "--config", coreDir.resolve("uniffi.toml").absolutePath,
    )
}

val buildHostRustCore by tasks.registering(Exec::class) {
    inputs.files(coreSourceInputs, workspaceManifest, workspaceLockfile)
    outputs.file(hostLibrary)
    commandLine(
        "cargo", "build",
        "--manifest-path", coreDir.resolve("Cargo.toml").absolutePath,
        "-p", "read-core",
    )
}

android.sourceSets["main"].java.srcDir(generatedDir)
android.sourceSets["main"].jniLibs.srcDir(jniLibsDir)

tasks.named("preBuild") { dependsOn(generateUniFFIKotlin) }
tasks.withType<Test>().configureEach {
    dependsOn(buildHostRustCore)
    inputs.file(hostLibrary)
    systemProperty("jna.library.path", hostLibrary.parentFile.absolutePath)
}

dependencies {
    implementation(libs.kotlinx.serialization.json)
    implementation("net.java.dev.jna:jna:5.14.0@aar")

    testImplementation(libs.junit)
    testImplementation("net.java.dev.jna:jna:5.14.0")
}
