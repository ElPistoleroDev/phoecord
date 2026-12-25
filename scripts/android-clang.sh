#!/usr/bin/env bash
# Phase 5: the linker `cargo build --target aarch64-linux-android` calls, and (5.2.1, as
# CC_aarch64_linux_android) the C compiler cc-rs build scripts want for the same target, such as
# wasmtime's helpers.c. Finds the NDK from the usual environment variables or SDK layout instead
# of a path hard-coded to one machine, and execs its versioned clang, which already knows the
# right sysroot for the API level named in its own file name.
set -euo pipefail

api=29 # README.md: "Android only (arm64, Android 9 or later)"; 9 is API 28, round up to 29.
target=aarch64-linux-android

root="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
if [[ -z "$root" ]]; then
   sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
   if [[ -n "$sdk" && -d "$sdk/ndk" ]]; then
      # The newest installed NDK, by directory name (NDK versions sort correctly as text).
      root=$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n1)
   fi
fi
if [[ -z "$root" ]]; then
   echo "android-clang.sh: no NDK found; set ANDROID_NDK_HOME (or ANDROID_SDK_ROOT/ANDROID_HOME with an ndk/ under it)" >&2
   exit 1
fi

for host in darwin-x86_64 linux-x86_64 windows-x86_64; do
   clang="$root/toolchains/llvm/prebuilt/$host/bin/$target$api-clang"
   if [[ -x "$clang" ]]; then
      exec "$clang" "$@"
   fi
done
echo "android-clang.sh: no $target$api-clang under $root/toolchains/llvm/prebuilt/*/bin" >&2
exit 1
