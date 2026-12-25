#!/usr/bin/env bash
# Smoke test on an emulator: install, launch, screenshots, still running, no crash.
set -u
APK="$1"; OUT="${2:-smoke-out}"
PKG=com.anuragstpl.beatkeeper
mkdir -p "$OUT"
adb shell settings put global hide_error_dialogs 1
adb shell settings put system screen_off_timeout 600000
adb shell svc power stayon true
adb shell input keyevent KEYCODE_WAKEUP
adb shell wm dismiss-keyguard || true
adb install -r -g "$APK"
sleep 30
adb logcat -c
adb shell am start -W -n "$PKG/.MainActivity"
sleep 20; adb exec-out screencap -p > "$OUT/01-launch.png"
sleep 10; adb exec-out screencap -p > "$OUT/02-after-30s.png"
PID=$(adb shell pidof "$PKG" | tr -d '\r')
adb logcat -d -b crash > "$OUT/crash.txt" 2>&1
adb logcat -d | grep -iE "$PKG|chromium|tauri|RustStdout|AndroidRuntime" | tail -400 > "$OUT/logcat.txt"
if [ -n "$PID" ] && ! grep -q "$PKG" "$OUT/crash.txt"; then
  echo PASS | tee "$OUT/result.txt"
else
  echo "FAIL pid=$PID" | tee "$OUT/result.txt"; exit 1
fi
