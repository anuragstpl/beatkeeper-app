# Beatkeeper

Metronome and tuner for Android and iOS. Free, with one small banner ad at the bottom.

Built with Rust: the audio engine (sample-accurate clicks, pitch detection) is plain Rust in
`crates/beatkeeper-core`, the app shell is [Tauri 2](https://tauri.app), and the screens are
HTML/CSS/TypeScript in `src/`. Native extras (AdMob banner, microphone permission, safe areas)
live in the local plugin `plugins/mobilekit` (Kotlin + Swift).

## Layout

| Path | What |
|---|---|
| `crates/beatkeeper-core` | Metronome engine, click sounds, YIN pitch detector, tap tempo. `cargo test` runs the tests. |
| `src-tauri` | Tauri app: audio streams (cpal → AAudio / Core Audio), commands, Android project in `gen/android`. |
| `plugins/mobilekit` | AdMob bottom banner, mic permission, insets, keep-awake, iOS audio session. |
| `src-tauri/ios-native` | The iOS banner view; it lives in the app target because Google's SDK is a binary framework. |
| `src` | Screens. |

## Build

Every push to `main` builds a debug APK on GitHub Actions (Actions → Android → artifact) and
checks the iOS build for the simulator.

Locally:

```bash
npm ci
npm run tauri android dev     # phone or emulator, needs Android Studio + NDK
npm run ios:init              # once, on a Mac: Xcode project + Google ads SDK (needs xcodegen)
npm run tauri ios dev         # needs a Mac with Xcode
```

## Ads

Live AdMob IDs (account `pub-8720815874378650`) are in `src/ads.ts`,
`src-tauri/gen/android/app/src/main/AndroidManifest.xml` and `src-tauri/Info.ios.plist`.
Debug builds always request Google's test units.

## Releasing on Google Play

1. Bump `version` in `package.json` and `src-tauri/tauri.conf.json`.
2. Run the **Release build** workflow (Actions tab), or push `main` to the `release`
   branch. It puts the
   unsigned bundle on the `release-artifacts` branch.
3. Sign it with the upload key (kept outside the repo):
   `jarsigner -keystore beatkeeper-upload.jks beatkeeper-X-unsigned.aab upload`
4. Upload the signed `.aab` in Play Console.

Privacy policy: [PRIVACY.md](PRIVACY.md).
