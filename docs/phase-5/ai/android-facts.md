# Discord Phoenix on Android: what is known before we start

Collected on 25.12.2026, from builds 356207 to 359211. Checked against 361205 the same day by reading the code; the results are below and the details in [`android-361205.md`](android-361205.md). Nothing has been run on a phone.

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
- The access gate is patched in the APK. The choice between the old client and Phoenix is not: it is a `SharedPreferences` switch the old client's JS sets, by an experiment looked up by id, not by name (`android-361205.md`, "How Phoenix is chosen and started"). The patcher does not need to touch either for the loader to load: our constructor only needs `libapp.so` itself to load, which only happens once the switch already picked Phoenix.
- The patched APK has to be signed with another key, so it does not install over Discord from the store: the user signs in again. We need a key of our own for this. Android wants one signer for all APKs of a split app, so `base.apk` and every split are signed again with that key, not only the patched one, and installed together (`adb install-multiple`). The patcher aligns first (libraries to 16 KB pages, as Discord ships them), then signs with v2, which Android 9 and later all check.
- Inline hooks: ShadowHook (MIT) works on arm64. The bridge does not need them.

## Checked on 361205

| Claim | Result |
|:--|:--|
| Phoenix is `libapp.so`, the library beside it is the JNI host | confirmed; 82 MB and 8.5 MB on this build |
| Splits per processor | confirmed; there is an x86_64 one too |
| The interface is Kotlin, drawing operations come in batches | the batches are confirmed; the interface itself was not studied |
| Requests and the gateway pass through Java, headers set by Rust | confirmed; the headers were not traced |
| The gateway's messages are already inflated | only with `zstd-stream`; on the `zlib-stream` fallback they are compressed |
| `GuestHost.invoke`, `GuestHost.applyOps`, `WasmRuntime.nativeDispatch` | confirmed |
| Names are numbers from a table in the dex | confirmed, on 359024 too |
| The network plugins need no locator at all | true for NoTrack; for MessageLogger the event table in `libapp.so` looked the better way, 5.2.2 took the bridge after all (`android-361205.md`) |
| `nativeDispatch` is honoured only on `wasm-guest` | Java calls it there; whether the library refuses other threads is not checked |
| Filtering through the JNI function table | not checked |
| Drawing operations not from the main thread; everything under "Getting in" | not checked |

## Known limit of NoTrack

At the bridge it stops Discord's own analytics (`/science`, `/metrics/v2`). Sentry crash reports, AppsFlyer and Google's SDKs are sent from Java past the bridge and are **not** stopped. The plugin's description on Android has to say so.
