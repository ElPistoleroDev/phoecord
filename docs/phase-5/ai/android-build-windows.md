# Building and checking on Windows

What differs from macOS and Linux when the Phase 5 crates are built on a Windows PC. Run on 26.12.2026 with NDK 30.0.16248370 and build-tools 36.0.0, in PowerShell.

## The linker, the C compiler and the archiver

`.cargo/config.toml` points to `scripts/android-clang.sh` and `scripts/android-ar.sh`. Windows cannot start a `.sh` file as a program, so cargo stops with `could not exec the linker … (os error 193)`. Set the three variables below instead: they win over the values in `.cargo/config.toml`, and nothing in the repository has to change.

```powershell
rustup target add aarch64-linux-android

$env:ANDROID_HOME = "C:\path\to\android-sdk"
$bin = "$env:ANDROID_HOME\ndk\30.0.16248370\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$bin\aarch64-linux-android29-clang.cmd"
$env:CC_aarch64_linux_android = "$bin\aarch64-linux-android29-clang.cmd"
$env:AR_aarch64_linux_android = "$bin\llvm-ar.exe"

cargo build --release --target aarch64-linux-android -p phoecord-loader-android
```

- Take the `.cmd` file: the one beside it without an extension is a shell script.
- `29` is the API level `scripts/android-clang.sh` uses; keep them the same.
- The variables last until the PowerShell window is closed.
- The result is `target\aarch64-linux-android\release\libpcl.so`.

## Checking the signature by hand

The patcher aligns and signs by itself (5.4.4). For that it needs neither the Android SDK nor Java. To check an APK it made with Google's own tool:

```powershell
& "$env:ANDROID_HOME\build-tools\36.0.0\apksigner.bat" verify --verbose --min-sdk-version 28 split_config.arm64_v8a.apk
```

Without `--min-sdk-version 28` a correctly signed configuration split fails with `DOES NOT VERIFY` and `Missing META-INF/MANIFEST.MF`. Such a split names no minimum Android version, so `apksigner` also asks for the old V1 signature, which the patcher leaves out on purpose. 28 is Android 9, the oldest version Phase 5 supports. `base.apk` passes either way.

`apksigner` comes with the SDK's build-tools and needs Java: set `JAVA_HOME` to a JDK. The patcher calls it only for a signing key made with Java 8's `keytool`.
