# Discord on Android, build 361205: what we found

Read on 25.12.2026 from 361.5 Alpha (`versionCode` 361205), with 359.24 Stable (359024) as the second build. Both carry Discord's own signature. **This is static reading: nothing has been run on a phone.** It checks [`android-facts.md`](android-facts.md) and holds the answer of 5.1.2.

## The answer of 5.1.2: go on

| Need | Way | State |
|:--|:--|:--|
| NoTrack | the bridge, `Networking.request` | Discord's own analytics (`/science`, `/metrics/v2`) pass there |
| MessageLogger | the table of gateway events inside `libapp.so` | create, update, delete and bulk delete found on both builds |
| `READY`, `READY_SUPPLEMENTAL`, sending | the bridge | the path is known; the event table does not serve these two |
| Our engine and network plugins | a separate Android crate | they pass `cargo check` for `aarch64-linux-android` unchanged |

## The app

- Phoenix is `libapp.so`: native code, no WebAssembly. 82 MB on arm64, stripped. It exports the app's entry points (`ld_start`, `ld_event` and others).
- `liblibdiscord_wasm_host.so` (8.5 MB) is the host: JNI, platform services and Discord's updater. The name is misleading, it holds no wasm engine. `libdiscord.so` is the C++ voice engine.
- The arm64-v8a, armeabi-v7a and x86_64 splits all hold `libapp.so`. Libraries are stored uncompressed, aligned to 16 KB and mapped from the APK (`extractNativeLibs` is false).
- Start of the libraries: Kotlin loads the host library, then finds and loads the APK's `libapp.so`, and gives its path to the host.
- The old client and Phoenix share the APK. The choice is read from the app's preferences; how it is made by default is **still open**, and with it 5.1.1.
- Discord can update `libapp.so` by itself, outside the APK. How such a copy is loaded is open. We have to search the library that is really loaded, never the file in the APK.

## The bridge

Confirmed: the three methods named in `android-facts.md`, the modules `Networking` and `WebSocket`, the thread `wasm-guest`, and the table of names in the dex.

- **Numbers.** Modules, methods, events and fields share one table; the number is the line in it. All 58 names a working bridge needs are present on both builds.
- **Frames.** Little-endian, 16 bytes of header: kind, module, method, call id, length of the arguments; then the arguments as tagged values, then the raw body. Kind 1 is a call, 2 its direct reply, 3 a host event, 4 a batch of events, each with its length. A call that starts with four zero bytes is a batch of drawing operations.
- **A request.** `Networking.request` carries id, method, URL, headers and body; the answer returns as the event `@http`.
- **The gateway.** Incoming messages arrive as the event `@ws`, outgoing ones leave through `WebSocket.sendText` and `sendBinary`. Java inflates them only when the address asks for `zstd-stream`. On the `zlib-stream` fallback the bytes on the bridge are still compressed.
- **Rust has no way of its own for HTTP:** neither library imports `connect` or an SSL function, and `libapp.so` says that it was built without its HTTP client.

## The event table

- One entry per event name with the address of its handler, which gets the event's data as JSON. The table with the message events has 90 entries on both builds; with the client's smaller tables it is 178 events on 361205 and 181 on 359024.
- It is better for MessageLogger than the bridge: compression does not matter, and an event can be left out without hiding its sequence number from the gateway session.
- It is **not** the exported `LIBDISCORD_REDUCERS_TABLE`: that one holds a part of the events, and no `MESSAGE_CREATE`, `MESSAGE_UPDATE` or `MESSAGE_DELETE`.
- `phoecord_sigs::android_events` finds it on both builds. The desktop's locator does not: it accepts only handlers listed in the unwind table, which covers about 2% of the code here.

## Our locators

`phoecord sigs` refuses the file: it knows no arm64 ELF. Run by hand with recovered function starts on 361205, of 105 locators 5 report a hit, at least one of them on the wrong function. 63 look for desktop interface code that is not there. So the desktop set does not carry over.

## What passes the bridge by

A filter there does not stop these, so NoTrack on Android must not promise "no tracking":

- crash reports, sent to Sentry from Java;
- AppsFlyer;
- Google's libraries (Firebase and others);
- Mux video statistics, when a video asks for them (whether real ones do is not checked);
- web pages inside the app.

## Our code

- `phoecord-core`, `-transport`, `-plugins`, `-plugin-runtime` and `-i18n` pass the check unchanged, and a test library with all built-in plugins links.
- `phoecord-sigs` needed one condition in `build.rs`: `desktop_locators` is on for Android arm64 (Nanda's yes, 25.12.2026). `arm64_desktop` and the desktop builds stay as they were.
- `phoecord-loader` is not meant for Android; the new crate drives the engine itself. It has to supply the folders, the settings, notifications and timers, because the shared defaults treat Android as desktop Linux.
- MessageLogger turns a delete into an update, so the way in must be able to change an event, not only drop it. On the phone it shows its text mark, not red rows, and has no entries in the message menu.

## Only a phone can tell

- Does Phoenix accept our own 204 answer to a request, and a changed event?
- Is the gateway JSON on Android? The library can do ETF too.
- What do the host's checks for unexpected libraries do? Only their names were seen (`integrity_native_libs`, `unexpected_libs`).
- Does Discord's own update of `libapp.so` leave us working?
