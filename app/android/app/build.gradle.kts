import java.util.Properties
import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

/** What is needed to sign a release: storeFile, storePassword, keyAlias and keyPassword. The file is never part of the repository. */
val key = rootProject.file("key.properties").takeIf { it.exists() }?.let { f -> Properties().apply { f.inputStream().use { load(it) } } }

/** The processors that Flutter was asked for. */
val asked = (findProperty("target-platform") as String? ?: "android-arm64").split(",")

android {
    namespace = "io.github.multix0.orion_dive"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "io.github.multix0.orion_dive"
        minSdk = 26
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
        // The side written in Rust exists for these two.
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    packaging {
        // Some plugins bring libraries for more processors. A device that finds one of its own would take the package and could not start it.
        val all = mapOf("android-arm" to "armeabi-v7a", "android-arm64" to "arm64-v8a", "android-x64" to "x86_64", "android-x86" to "x86")
        for ((platform, abi) in all) if (platform !in asked) jniLibs.excludes += "**/$abi/*.so"
    }

    signingConfigs {
        if (key != null) create("own") {
            storeFile = rootProject.file(key.getProperty("storeFile"))
            storePassword = key.getProperty("storePassword")
            keyAlias = key.getProperty("keyAlias")
            keyPassword = key.getProperty("keyPassword")
        }
    }

    buildTypes {
        release {
            // Without a key of your own the package is signed for tests. Android installs it, but not over one with another key.
            signingConfig = signingConfigs.getByName(if (key != null) "own" else "debug")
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

/**
 * The side of the program that is written in Rust, for the processors that Flutter was asked for. Cargo builds it, unless
 * ORION_DIVE_NATIVE names a folder where it already lies as <abi>/liborion_dive.so. The codecs in it are written in C++, and
 * Android has no runtime for that, so the one of the NDK goes with it.
 */
abstract class BuildNative : DefaultTask() {
    @get:Input abstract val platforms: ListProperty<String>
    @get:Input abstract val lowest: Property<Int>
    @get:Input @get:Optional abstract val finished: Property<String>
    @get:Internal abstract val sources: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:OutputDirectory abstract val out: DirectoryProperty
    @get:Inject abstract val system: ExecOperations

    // Only Cargo knows what has changed.
    init { outputs.upToDateWhen { false } }

    @TaskAction
    fun build() {
        for (platform in platforms.get()) {
            val (abi, target) = when (platform) {
                "android-arm64" -> "arm64-v8a" to "aarch64-linux-android"
                "android-x64" -> "x86_64" to "x86_64-linux-android"
                else -> continue
            }
            val made = if (finished.isPresent) File(finished.get(), "$abi/liborion_dive.so") else cargo(target)
            made.copyTo(out.file("$abi/liborion_dive.so").get().asFile, overwrite = true)
            File(tools(), "sysroot/usr/lib/$target/libc++_shared.so").copyTo(out.file("$abi/libc++_shared.so").get().asFile, overwrite = true)
        }
    }

    private val os get() = System.getProperty("os.name").lowercase()

    /** What the NDK has for this computer. */
    private fun tools(): File {
        val host = if ("windows" in os) "windows-x86_64" else if ("mac" in os) "darwin-x86_64" else "linux-x86_64"
        return ndk.get().dir("toolchains/llvm/prebuilt/$host").asFile
    }

    private fun cargo(target: String): File {
        val (script, exe) = if ("windows" in os) ".cmd" to ".exe" else "" to ""
        val tools = File(tools(), "bin")
        val into = System.getenv("CARGO_TARGET_DIR")?.let(::File) ?: sources.dir("target").get().asFile
        val clang = File(tools, "$target${lowest.get()}-clang$script").path
        val name = target.replace('-', '_')
        system.exec {
            workingDir(sources)
            commandLine("cargo", "build", "--release", "--lib", "-p", "dive-ffi", "--target", target, "--target-dir", into.path)
            environment("ANDROID_NDK_HOME", ndk.get().asFile.path)
            environment("ANDROID_NDK_ROOT", ndk.get().asFile.path)
            environment("CARGO_TARGET_${name.uppercase()}_LINKER", clang)
            environment("CC_$name", clang)
            environment("CXX_$name", File(tools, "$target${lowest.get()}-clang++$script").path)
            environment("AR_$name", File(tools, "llvm-ar$exe").path)
        }
        return File(into, "$target/release/liborion_dive.so")
    }
}

androidComponents {
    onVariants { variant ->
        val native = tasks.register<BuildNative>("buildNative${variant.name.replaceFirstChar(Char::uppercase)}") {
            platforms = asked
            lowest = variant.minSdk.apiLevel
            finished = providers.environmentVariable("ORION_DIVE_NATIVE")
            sources = rootProject.layout.projectDirectory.dir("../..")
            ndk = sdkComponents.ndkDirectory
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(native, BuildNative::out)
    }
}
