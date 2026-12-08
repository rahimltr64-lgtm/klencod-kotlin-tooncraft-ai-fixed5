import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// The Rust half of the app: the `tooncraft-core` crate (crates/core) in the ToonCraft cargo
// workspace, one folder up.
val cargoWorkspaceDir: File = rootDir.parentFile
val rustAbis: List<String> =
    providers.gradleProperty("tooncraft.abis").getOrElse("arm64-v8a,x86_64").split(',').map { it.trim() }.filter { it.isNotEmpty() }
val minApi = 28

// The app's version (its name): gradle.properties' tooncraft.version, or the version tag's when
// the release workflow builds a release.
val appVersion: String = providers.gradleProperty("tooncraft.version").get().also { v ->
    require(Regex("""\d+\.\d+\.\d+(-[0-9A-Za-z-]+?(\.\d+)?)?""").matches(v)) {
        "tooncraft.version $v is not a version like 1.2.3, 1.2.3-beta or 1.2.3-beta.4"
    }
}

// The version code rises with every build, so an installer takes each later build as an update:
// the commits up to the one built (`git rev-list --count HEAD`; a clone needs its whole history,
// in CI checkout's fetch-depth 0), or -Ptooncraft.buildNumber=<n> for a copy without git; times
// ten plus the ABI of a one-ABI build (armeabi-v7a 1, arm64-v8a 2, x86_64 3; 0 for several), so
// each APK of a build has its own code. Every APK before this had 1992, so a code must pass it.
val lastFixedVersionCode = 1992
val buildCommits: Pair<Int, Boolean> = run {
    providers.gradleProperty("tooncraft.buildNumber").orNull?.let { listed ->
        val n = requireNotNull(listed.trim().toIntOrNull()?.takeIf { it > 0 }) { "tooncraft.buildNumber $listed is not a count" }
        return@run n to false
    }
    fun git(vararg args: String): String? = runCatching {
        val out = providers.exec {
            commandLine("git", *args)
            workingDir = cargoWorkspaceDir
            isIgnoreExitValue = true
        }
        out.standardOutput.asText.get().trim().takeIf { out.result.get().exitValue == 0 }
    }.getOrNull()
    val count = git("rev-list", "--count", "HEAD")?.toIntOrNull()
        ?: error("the version code counts the commits, but git can't (no git, or not a clone): pass -Ptooncraft.buildNumber=<n>")
    require(git("rev-parse", "--is-shallow-repository") != "true") {
        "a shallow clone counts only $count commits, so its version code would fall behind: fetch the whole history (git fetch --unshallow; in CI checkout's fetch-depth: 0) or pass -Ptooncraft.buildNumber=<n>"
    }
    count to true
}
val appVersionCode: Int = run {
    val abi = when (rustAbis.singleOrNull()) {
        "armeabi-v7a" -> 1
        "arm64-v8a" -> 2
        "x86_64" -> 3
        else -> 0
    }
    val code = buildCommits.first * 10 + abi
    require(code > lastFixedVersionCode && buildCommits.first < 200_000_000) {
        "version code $code (build ${buildCommits.first}) is not past $lastFixedVersionCode, the code every APK before had"
    }
    code
}

// The release key, when the build is given one (the release workflow passes it from the
// repository's secrets). Without one a release build is signed with the debug key: it installs,
// but it can't update a published release; or, with -Ptooncraft.unsigned=true, not signed at all.
val releaseKeystore: String? = providers.environmentVariable("TOONCRAFT_KEYSTORE").orNull
val unsignedRelease: Boolean = providers.gradleProperty("tooncraft.unsigned").orNull == "true"

/** rustup's `cargo` (Android Studio may not see rustup's PATH), else `cargo` from PATH; `CARGO` overrides. */
val cargoExecutable: String = run {
    val exe = if (System.getProperty("os.name").lowercase().startsWith("windows")) "cargo.exe" else "cargo"
    val rustup = File(System.getProperty("user.home"), ".cargo/bin/$exe")
    providers.environmentVariable("CARGO").orNull ?: if (rustup.isFile) rustup.absolutePath else exe
}

/** Builds `libtooncraft_core.so` (release profile) for each ABI with cargo-ndk. */
abstract class CargoNdkBuild : DefaultTask() {
    @get:Inject abstract val execOperations: ExecOperations
    @get:Input abstract val cargo: Property<String>
    @get:Input abstract val workspaceDir: Property<String>
    @get:Input abstract val ndkDir: Property<String>
    @get:Input abstract val abis: ListProperty<String>
    @get:Input abstract val apiLevel: Property<Int>
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun build() {
        val targets = abis.get().flatMap { listOf("-t", it) }
        val out = outputDir.get().asFile.absolutePath
        // the library mustn't hold the paths it was built in (panic locations name source files)
        val cargoHome = System.getenv("CARGO_HOME")?.takeIf { it.isNotBlank() } ?: File(System.getProperty("user.home"), ".cargo").absolutePath
        val remap = listOf(
            "--remap-path-prefix=${File(workspaceDir.get()).absolutePath}=/tooncraft",
            "--remap-path-prefix=$cargoHome=/cargo",
        )
        execOperations.exec {
            workingDir(workspaceDir.get())
            environment("ANDROID_NDK_HOME", ndkDir.get())
            environment("CARGO_ENCODED_RUSTFLAGS", remap.joinToString("\u001f"))
            commandLine(
                listOf(cargo.get(), "ndk") + targets +
                    listOf("--platform", apiLevel.get().toString(), "-o", out, "build", "--release", "-p", "tooncraft-core", "--lib"),
            )
        }
        // only the app's library ships (cargo-ndk copies any other shared library cargo left)
        File(out).walk().filter { it.isFile && it.name != "libtooncraft_core.so" }.forEach { it.delete() }
    }
}

/** Generates the Kotlin bindings from the library cargo built (UniFFI library mode). */
abstract class UniffiBindgen : DefaultTask() {
    @get:Inject abstract val execOperations: ExecOperations
    @get:Input abstract val cargo: Property<String>
    @get:Input abstract val workspaceDir: Property<String>
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val library: RegularFileProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        execOperations.exec {
            workingDir(workspaceDir.get())
            commandLine(
                cargo.get(), "run", "--quiet", "-p", "tooncraft-bindgen", "--",
                "generate", library.get().asFile.absolutePath, "--language", "kotlin", "--out-dir", out.absolutePath, "--no-format",
            )
        }
    }
}

android {
    namespace = "io.github.artcraftandroid.tooncraft"
    compileSdk = 37
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "io.github.artcraftandroid.tooncraft"
        minSdk = minApi
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersion
        ndk { abiFilters.addAll(rustAbis) }
    }

    androidResources {
        // aapt's own pattern; the icons' masters and slots (assets/icons), the sources of the
        // icons the core holds; and the app icon's sizes for the desktop and its packages
        // (assets/app-icon; the launcher's layers are in res): none read by the app
        ignoreAssetsPattern = "!.svn:!.git:!.ds_store:!*.scc:.*:<dir>_*:!CVS:!thumbs.db:!picasa.ini:!*~:<dir>icons:<dir>app-icon"
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = providers.environmentVariable("TOONCRAFT_KEYSTORE_PASSWORD").orNull
                keyAlias = providers.environmentVariable("TOONCRAFT_KEY_ALIAS").orNull
                keyPassword = providers.environmentVariable("TOONCRAFT_KEY_PASSWORD").orNull
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = if (unsignedRelease) null else signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
            vcsInfo { include = false }
        }
    }
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
    }
}

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar { it.uppercase() }
        val cargoBuild = tasks.register<CargoNdkBuild>("cargoBuild$name") {
            group = "rust"
            description = "Builds libtooncraft_core.so for $rustAbis"
            cargo.set(cargoExecutable)
            workspaceDir.set(cargoWorkspaceDir.absolutePath)
            ndkDir.set(androidComponents.sdkComponents.ndkDirectory.map { it.asFile.absolutePath })
            abis.set(rustAbis)
            apiLevel.set(minApi)
            // cargo knows what changed
            outputs.upToDateWhen { false }
        }
        val bindgen = tasks.register<UniffiBindgen>("uniffiBindgen$name") {
            group = "rust"
            description = "Generates the Kotlin bindings of libtooncraft_core.so"
            cargo.set(cargoExecutable)
            workspaceDir.set(cargoWorkspaceDir.absolutePath)
            library.set(cargoBuild.flatMap { it.outputDir.file("${rustAbis.first()}/libtooncraft_core.so") })
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoBuild, CargoNdkBuild::outputDir)
        variant.sources.java?.addGeneratedSourceDirectory(bindgen, UniffiBindgen::outputDir)
        // the interface font (and its licence), shared with the desktop app
        variant.sources.assets?.addStaticSourceDirectory(cargoWorkspaceDir.resolve("assets").absolutePath)
    }
}

tasks.configureEach {
    if (name.contains("ArtProfile")) enabled = false
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.input.motionprediction)
    implementation(libs.jna) { artifact { type = "aar" } }
    testImplementation(libs.junit)
}

// The unit tests check the version code against the commits (VersionCodeTest).
tasks.withType<Test>().configureEach {
    systemProperty("tooncraft.versionCode", appVersionCode)
    systemProperty("tooncraft.buildCommits", buildCommits.first)
    systemProperty("tooncraft.commitsCounted", buildCommits.second)
    systemProperty("tooncraft.abis", rustAbis.joinToString(","))
    systemProperty("tooncraft.lastFixedVersionCode", lastFixedVersionCode)
}
