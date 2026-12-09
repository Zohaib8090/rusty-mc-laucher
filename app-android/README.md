# Rusty Launcher — Android build

Builds an installable **arm64-v8a** debug APK of Rusty Launcher.

- Package id: `dev.rustylauncher.app`
- Label: Rusty Launcher
- Min SDK 24, target SDK 35
- Permissions: `INTERNET` only
- Activity: `NativeActivity` loading `libapp_android.so` (entry point `android_main`)

## Build

Requirements (already installed on the dev laptop): Rust with target `aarch64-linux-android`,
`cargo-ndk`, NDK `28.2.13676358`, SDK build-tools 35, Java (`keytool`).

```bash
app-android/package-apk.sh
```

To re-package without rebuilding the library:

```bash
app-android/package-apk.sh --skip-build
```

Output:

```
target/android-apk/rusty-launcher-debug.apk
```

The library is built with the `android` cargo profile (`opt-level = "s"`, thin LTO, one
codegen unit, stripped). The desktop build (`release`/`dev`) does not use it.

The script signs with the standard local Android debug keystore `~/.android/debug.keystore`
(created automatically if missing). It is a throwaway key, not for release. Never commit keystores.

## Checks

```bash
ls -lh target/android-apk/rusty-launcher-debug.apk
$HOME/Android/Sdk/build-tools/35.0.0/aapt2 dump badging target/android-apk/rusty-launcher-debug.apk
```

## Install

Not done by the build script. Install only on the owner's phone, with his go-ahead:

```bash
adb devices
adb install -r target/android-apk/rusty-launcher-debug.apk
```

## Notes

- Do not accept new SDK licences. Do not add SDK platforms 36.1 or 37.2 to the build path: Slint gets confused. The script pins `android-35`.
- The desktop app is untouched by this packaging.
