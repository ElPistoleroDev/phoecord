# Discord Phoenix on Android: what is known before we start

Read on 25.12.2026 in the open code of the mod whose files we already use under EUPL-1.2 (its repository is named in `LICENSES/`), which runs on Android. **None of this has been checked by us.** 5.1.1 confirms or corrects it on the newest build. Code may be taken from there: then the file goes on the list in `LICENSES/`, with the header our other such files have. Its name is written nowhere else.

## The app

- One package, `com.discord`, holds the old client and Phoenix. It comes as split APKs: `base`, one per processor (`config.arm64_v8a`, `config.armeabi_v7a`), screen density and language. `versionCode` is the build, such as 356207.
- Phoenix is `lib/arm64-v8a/libapp.so` since 358207: 95 MB, stripped. `liblibdiscord_wasm_host.so` beside it is then a 12 MB JNI shim that opens it. Before that build the shim was the whole client. The 32-bit copy is Thumb-2 and compiled differently: the trial leaves it out.
- The interface is Kotlin. Rust sends it batches of drawing operations; there is no GPUI, so nothing of our screen part carries over.

## The bridge: probably the shortest way in

- **Requests and the gateway pass through Java.** Rust asks the host module `Networking` to send an HTTP request and `WebSocket` to send a gateway message; the answers come back the same way, the gateway's already inflated. Java only carries them, with all headers set by Rust.
- Rust to Java: `GuestHost.invoke([B)[B` and `GuestHost.applyOps([BI)V`. Java to Rust: `WasmRuntime.nativeDispatch(J[B)Z`. The other mod filters both sides through the JNI function table and `RegisterNatives`, without one address in Discord's library.
- So the network plugins may need **no locator at all**: that is our proxy's job done at this bridge, like the in-process transport on the desktop. Our plugin chain takes decoded requests and dispatches either way.
- `nativeDispatch` is honoured only on the thread `wasm-guest`; drawing operations must not be sent from the main thread.
- Modules, methods and fields are numbers that change with builds. They are read at start from the table of names in the app's dex.

## Getting in

- The loader is a library named in place of `liblog.so` in the `DT_NEEDED` of Discord's native library, inside the processor's split. Its constructor runs before Discord's code.
- The access gate and the choice between the old client and Phoenix are patched in the APK. Newer builds look the experiment up by id, so its name no longer leads to the function.
- The patched APK has to be signed with another key, so it does not install over Discord from the store: the user signs in again. We need a key of our own for this; the other mod's key is not ours to use.
- Inline hooks: ShadowHook (MIT) works on arm64. The bridge does not need them.

## What to take a look at there

| For | Where |
|:--|:--|
| Patching and signing the APK, in Rust | `crates/patcher` |
| The bridge's two filters | `crates/runtime-mobile/src/bridge` |
| Requests, `READY` and the gateway | `crates/runtime-mobile/src/{discord,socket,host}.rs` |
| The bridge's encoding | `crates/wire` |
| Modules, methods and views of build 356207 | `docs/phoenix-356207.md` |
| Building on Windows and testing on a phone | `AGENTS.md` |
