# Building

One Flutter program, with a core in Rust. The Flutter build calls Cargo by itself, so one command makes the whole thing.

| For | Needed besides [Rust](https://rustup.rs) and Flutter 3.44 |
|---|---|
| Linux | `clang cmake ninja-build nasm pkg-config libgtk-3-dev libasound2-dev` (names on Debian and Ubuntu) |
| Windows | Visual Studio Build Tools with "Desktop development with C++", and [NASM](https://nasm.us) in the path |
| Android | the Android SDK with the NDK 28.2, and `rustup target add aarch64-linux-android x86_64-linux-android` |

```sh
cd app
flutter run                        # on this computer or on the phone that is plugged in
flutter build linux --release      # build/linux/x64/release/bundle
flutter build windows --release    # build\windows\x64\runner\Release
flutter build apk --release --split-per-abi
```

## Packages

```sh
APPIMAGE_RUNTIME=runtime-x86_64 packaging/linux/pack.sh x64 app/build/linux/x64/release/bundle out
packaging/windows/pack.sh app/build/windows/x64/runner/Release out
```

The first makes a `.deb` and an AppImage, the second an installer. What each one needs stands at its top. Build on the oldest Linux that shall run
the result: the packages that are released come from Debian 12.

## For another processor

`ORION_DIVE_NATIVE` names a folder in which the finished Rust side already lies, and then Cargo is not called. This is how the package for the
Raspberry Pi is made on a PC. For Android the folder holds one folder for each kind of processor, such as `arm64-v8a`. The build puts the C++
library of the NDK beside ours, which needs it, and leaves out what the plugins bring for processors that were not asked for.

## A changed library

`third_party/netwatch` is a copy of one crate of the network library with a single change for Android. `CHANGED.md` in that folder says what it is
and when the copy can go.

## Signing for Android

`app/android/key.properties` with `storeFile`, `storePassword`, `keyAlias` and `keyPassword` signs a release. Without that file the debug key does,
which is good enough for your own phone. The file is never part of the repository.
