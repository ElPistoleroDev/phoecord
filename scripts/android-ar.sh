#!/usr/bin/env bash
# Phase 5, 5.2.1: the archiver `cc-rs` build scripts (wasmtime's `helpers.c`, for one) want for
# aarch64-linux-android, under the same name `android-clang.sh` uses for the NDK itself.
set -euo pipefail

root="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
if [[ -z "$root" ]]; then
   sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
   if [[ -n "$sdk" && -d "$sdk/ndk" ]]; then
      root=$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n1)
   fi
fi
if [[ -z "$root" ]]; then
   echo "android-ar.sh: no NDK found; set ANDROID_NDK_HOME (or ANDROID_SDK_ROOT/ANDROID_HOME with an ndk/ under it)" >&2
   exit 1
fi

for host in darwin-x86_64 linux-x86_64 windows-x86_64; do
   ar="$root/toolchains/llvm/prebuilt/$host/bin/llvm-ar"
   if [[ -x "$ar" ]]; then
      exec "$ar" "$@"
   fi
done
echo "android-ar.sh: no llvm-ar under $root/toolchains/llvm/prebuilt/*/bin" >&2
exit 1
