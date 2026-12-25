# Discord Phoenix on Android: what is known before we start

Collected on 25.12.2026, from builds 356207 to 359211. What 5.1.1 and 5.1.2 confirmed or corrected on 361205 is in [`android-361205.md`](android-361205.md); the rest is still unchecked.

## The app

- One package, `com.discord`, holds the old client and Phoenix. It comes as split APKs: `base`, one per processor (`config.arm64_v8a`, `config.armeabi_v7a`), screen density and language. `versionCode` is the build, such as 356207.
- Phoenix is `lib/arm64-v8a/libapp.so` since 358207: 95 MB, stripped. `liblibdiscord_wasm_host.so` beside it is then a 12 MB JNI shim that opens it. Before that build the shim was the whole client. The 32-bit copy is Thumb-2 and compiled differently: the trial leaves it out.
- The interface is Kotlin. Rust sends it batches of drawing operations; there is no GPUI, so nothing of our screen part carries over.

## The bridge: probably the shortest way in

- **Requests and the gateway pass through Java.** Rust asks the host module `Networking` to send an HTTP request and `WebSocket` to send a gateway message; the answers come back the same way, the gateway's already inflated. Java only carries them, with all headers set by Rust.
- Rust to Java: `GuestHost.invoke([B)[B` and `GuestHost.applyOps([BI)V`. Java to Rust: `WasmRuntime.nativeDispatch(J[B)Z`. Both sides can be filtered through the JNI function table and `RegisterNatives`, without one address in Discord's library.
- So the network plugins may need **no locator at all**: that is our proxy's job done at this bridge, like the in-process transport on the desktop. Our plugin chain takes decoded requests and dispatches either way.
- `nativeDispatch` is honoured only on the thread `wasm-guest`; drawing operations must not be sent from the main thread.
- Modules, methods and fields are numbers that change with builds. They are read at start from the table of names in the app's dex.

## Getting in

- The loader is a library named in place of `liblog.so` in the `DT_NEEDED` of Discord's native library, inside the processor's split. Its constructor runs before Discord's code.
- The access gate and the choice between the old client and Phoenix are patched in the APK. Newer builds look the experiment up by id, so its name no longer leads to the function.
- The patched APK has to be signed with another key, so it does not install over Discord from the store: the user signs in again. We need a key of our own for this.
- Inline hooks: ShadowHook (MIT) works on arm64. The bridge does not need them.
