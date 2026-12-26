# Discord on Android, build 361205: what we found

Read on 25.12.2026 from 361.5 Alpha (`versionCode` 361205), with 359.24 Stable (359024) as the second build. Both carry Discord's own signature. **This is static reading: nothing has been run on a phone.** It checks [`android-facts.md`](android-facts.md) and holds the answers of 5.1.1 and 5.1.2.

## The answer of 5.1.2: go on

| Need | Way | State |
|:--|:--|:--|
| NoTrack | the bridge, `Networking.request` | Discord's own analytics (`/science`, `/metrics/v2`) pass there |
| MessageLogger | the table of gateway events inside `libapp.so` | create, update, delete and bulk delete found on both builds; 5.2.2 uses the bridge instead, see below |
| `READY`, `READY_SUPPLEMENTAL`, sending | the bridge | the path is known; the event table does not serve these two |
| Our engine and network plugins | a separate Android crate | they pass `cargo check` for `aarch64-linux-android` unchanged |

## The app

- Phoenix is `libapp.so`: native code, no WebAssembly. 82 MB on arm64, stripped. It exports the app's entry points (`ld_start`, `ld_event` and others).
- `liblibdiscord_wasm_host.so` (8.5 MB) is the host: JNI, platform services and Discord's updater. The name is misleading, it holds no wasm engine. `libdiscord.so` is the C++ voice engine.
- The arm64-v8a, armeabi-v7a and x86_64 splits all hold `libapp.so`. Libraries are stored uncompressed, aligned to 16 KB and mapped from the APK (`extractNativeLibs` is false).
- Start of the libraries: Kotlin loads the host library, then finds and loads the APK's `libapp.so`, and gives its path to the host.
- The old client and Phoenix share the APK. How the choice is made and kept: below, "How Phoenix is chosen and started" (5.1.1).
- Discord can update `libapp.so` by itself, outside the APK: below, "Discord's own update of `libapp.so`" (5.1.1).

## How Phoenix is chosen and started

Read from the app's Kotlin (jadx on both builds; class names below are 361205's, obfuscated and different on another build, the packages are not). This closes 5.1.1's first half.

- **The switch.** `SharedPreferences` file `discord_fat_client`, key `launch_client`, value `"phoenix"` or `"legacy"`; absent means legacy (`com.discord.phoenix_launch.PhoenixLaunch.b`, enum `ri.j`). A second file, `pk.a.PHOENIX_LAUNCH`'s own prefs, holds `rollout_owner_id` and `rollout_client`: a crash-loop escape hatch, not the switch itself.
- **Who sets it.** `com.discord.phoenix_launch.PhoenixLaunchModule`, a React Native bridge module (`setClient`, `setRollout`, `getState`), called from the old client's own JS. The percentage rollout and the experiment lookup happen there, by numeric id, matching `android-facts.md`'s "looked up by id" note; nothing native picks a side on its own.
- **The gate, each launch.** `PhoenixLaunch.u(context)`: `launch_client == "phoenix"` **and** `ri.t.a()`, which only checks that `liblog.so`'s `BaseDexClassLoader` already resolves `libdiscord_wasm_host` (i.e. this build and processor split actually ship the Phoenix host) — a capability probe, not a remote flag. Three failed Phoenix launches in a row with no `phoenix_welcome_pending`/`rollout_owner_id` cover (`PhoeCordLaunch.u`'s crash-loop branch) reset the switch to `legacy` by itself.
- **The activity check.** `PhoenixLaunch.q(context)`: Phoenix's `MainActivity` must resolve in this build's manifest. `android-facts.md`'s "looked up by id" line is about this: older builds could be grepped by an experiment's name string, current ones only by id.
- **The actual start.** `FatClient.start(application, warm)` → `FatClient.h`, called once per process from `PhoenixLaunch.w`, which also flips `last_launch_client` in `discord_fat_client` to `"phoenix"`/`"legacy"` after the fact (`FatClient.i` reads that key too, so a later push or activity in the same process agrees with the first choice even if the user-set switch changes mid-process).
- **Our loader runs regardless.** Its `.init_array` constructor fires when `libapp.so` is `dlopen`'d, which only happens after `u()`+`q()` pick Phoenix; getting Phoenix selected by default is a JS/experiment matter (out of this trial's scope), not something the loader or patcher need to force.

## Discord's own update of `libapp.so`

`com.discord.nativeapp.ota.OtaRuntime` and `bi.m` (jadx names on 361205). Closes 5.1.1's second half.

- `OtaRuntime.nativeApplyNative` is a binary patch applied to a known base `libapp.so` (by SHA-256 and size of base, patch and result), writing a new file; `libdiscord_wasm_host`'s own updater drives it, outside the APK entirely.
- Finding the library that is *really* loaded, never trusting the file in the APK: `bi.m.l` takes a list of candidate APK paths, keeps a JSON manifest (`key`, `abi`, `sha256`, `size`, `apk`, `offset`) cached by key, and otherwise scans each candidate for an uncompressed `lib/<abi>/libapp.so` zip entry, verifying it by CRC-32 and SHA-256 as it reads it once. The `offset` it records is the entry's position in that APK file: Phoenix's host maps the library straight out of the APK (or the OTA file) at that offset, the same way our patcher's own split reading does.
- This scan is structural (zip entry presence, not a hash comparison to any prior value), so a 9-byte `DT_NEEDED` rename does not make Discord's own locate logic reject the file; only the OS-level signature check does, which the patcher's own re-signing answers.
- Whether an OTA update actually lands on top of our patched copy, and what that does to our loader, is 5.1.4's: only a phone has a real update channel.

## The bridge

Confirmed: the three methods named in `android-facts.md`, the modules `Networking` and `WebSocket`, the thread `wasm-guest`, and the table of names in the dex.

- **Numbers.** Modules, methods, events and fields share one table; the number is the line in it. All 58 names a working bridge needs are present on both builds.
- **Frames.** Little-endian, 16 bytes of header: kind, module, method, call id, length of the arguments; then the arguments as tagged values, then the raw body. Kind 1 is a call, 2 its direct reply, 3 a host event, 4 a batch of events, each with its length. A call that starts with four zero bytes is a batch of drawing operations.
- **A request.** `Networking.request` carries id, method, URL, headers and body; the answer returns as the event `@http`.
- **The gateway.** Incoming messages arrive as the event `@ws`, outgoing ones leave through `WebSocket.sendText` and `sendBinary`. Java inflates them only when the address asks for `zstd-stream`. On the `zlib-stream` fallback the bytes on the bridge are still compressed.
- **Rust has no way of its own for HTTP:** neither library imports `connect` or an SSL function, and `libapp.so` says that it was built without its HTTP client.

## How our code gets on the bridge (5.2.2)

Read from the host library and the app's Java; the code is built and tested on a desktop, **not run on a phone**.

- **Rust to Java.** The host library calls `GuestHost.invoke` through `CallObjectMethodA` of ART's JNI table, the first of two entries we replace. Drawing operations come the same way behind four zero bytes, or through `CallVoidMethodA` to `applyOps`, the second one; only the settings page looks at them (below).
- **Java to Rust.** `nativeDispatch` and `nativeDestroy` are exports of the host library, bound by name. `RegisterNatives` binds them to ours, which call the exports.
- **An answer of our own.** Rust takes events only on its own thread and not from inside its call. `GuestHost.turnFailed()` queues a task that calls `nativeDispatch` with an empty array on that thread; ours exchanges the empty array for the answer. A request is held back only once the answer is queued.
- **A request of our own (5.4.2).** A plugin's request to Discord goes to Java as Rust's do, through `GuestHost.invoke` at the end of a `nativeDispatch`, and its `@http` is taken out of its batch before Rust sees it: [`android-plugins.md`](android-plugins.md), "Requests of our own to Discord", with what is still to be read in the app's Java.
- **A miss** (a class, a method, the table of names, the engine) leaves Discord as if we were not there, with one line in the log. Requests before the first event a guest gets pass too.
- **NoTrack** answers `/science` and `/metrics/v2` with 204, as an `@http` event with `id` and `status`. What it does not stop is below, "What passes the bridge by".
- **MessageLogger** reads the gateway in the `@ws` events of `nativeDispatch` batches, not in the event table inside `libapp.so`: the way in is there already, it needs no address, it shows `READY`, and events of our own can go the same way. A delete goes on as a `MESSAGE_UPDATE` with the same `s`; a dropped event keeps its `s` under a name the client does not know. A loaded history is read and changed in the `@http` answers: deleted messages are put back, and edited ones get their earlier versions again.
- **What it shows.** "Deleted" and the earlier versions as text in the message. No red rows, menu entries or confirmation window. Phoenix's own message cache is not read: a second SQLite in the process could take away the locks Discord's holds on the file.
- **What it does not see.** With `zlib-stream` or ETF instead of JSON every event passes as it came.
- **Its file.** `<files>/phoecord/plugins/message_logger/messages.jsonl` in the app's private folder, one line per kept delete or edit, trimmed above 16 MB, written on Discord's `wasm-guest` thread.
- **Cost.** While a gateway plugin is on, every dispatch is parsed, as on the desktop. A made-up `READY` of 2.9 MB takes 80 ms on a Mac, on the thread that calls `nativeDispatch`; a phone is slower.
- **Switches (5.2.3).** `/phoecord plugins` lists the plugins, `/phoecord toggle` switches one: at once, and kept in `<files>/phoecord/config.toml`. The command is added to the answers with Discord's lists of commands and its call is answered at the bridge, so nothing of it reaches Discord. Tested with made-up frames only: whether Phoenix on Android asks for those lists the way the desktop does has to be seen live.
- **Two bad starts.** Each start asks Android how the last one ended (Android 11 and later). After two in a row that crashed or hung within 75 seconds, all plugins are switched off in `config.toml`, with a line in the log. An app swiped away or closed for memory does not count. On Android 9 and 10 this does not work.
- Gateway messages of plugins to Discord have no way out here yet. Which other plugins run here, and what the rest lack: [`android-plugins.md`](android-plugins.md).
- The log is also in logcat: `adb logcat -s PhoeCord`.

## The settings page (5.4.1)

A "PhoeCord" row in Discord's own Settings, behind it a page with a switch for each plugin, and behind a plugin's row a page with its settings. The row, the first page and the switches work in an emulator ([`android-359024-live.md`](android-359024-live.md)); the pages of the plugins are tested on a desktop against a small Java of our own and **not run on Android yet**. The code is `phoecord-android-ui`, the calls are in `phoecord-loader-android`.

- **Drawing.** Phoenix's Rust sends batches: a version byte, then operations that create, change, order and delete numbered views (`navigator`, `view`, `text`, `image`, `scroll` and others). Java sends events back in `nativeDispatch`: `00 00 00 00 01 01`, the view, the event, its value.
- **The row.** The list of settings is known by its row `settings.row.logout`. The batch that draws it gets our views (numbers from `0x50000000` on) and a list of children with ours in it, right behind the search box. As Rust never learns of our row, every later change it makes to that list is written anew with ours in it.
- **The page** is one more page on the navigator Settings are on. Back, by the arrow or by a gesture, is ours while the page is open. When Rust moves that navigator by itself, our page closes.
- **A switch** writes `config.toml` and takes effect at once, like `/phoecord toggle`. `commands` is not in the list; the texts are those of `/phoecord plugins`. A plugin switched by the chat command while the page is open shows it after the next press or when the page is opened again.
- **A plugin's settings.** A plugin that has some has two places to press in its row: the text with the arrow opens its page, the switch switches it. They stand side by side, so that it does not matter which of two nested views Java gives a press to. The settings, their names and defaults are the desktop's (`phoecord_plugins::settings`); a change goes into `config.toml` and to the running plugin as the desktop's tab does it (`Shared::persist`, `Engine::apply`). What is shown and what is not: "The settings of the plugins" below.
- **Back** goes from a plugin's page to the list and from there to Discord's settings, by the arrow and by the system's button. Our pages are one or two on top of Rust's. When Rust moves the navigator by itself, both close.
- **Threads.** Our drawing goes out at the end of a `nativeDispatch`, after Discord's own has returned: that is the thread `wasm-guest`, on which Rust draws too, so the two cannot cross and Rust is in no call. If that is not so (the main thread, Settings drawn on another thread, a dispatch inside a call), nothing is drawn or a later turn is asked for.
- **Names.** Views have their own table of names, not the one of modules and methods: the numbers of properties and events are places in it. It is read from the dex at start, as the strings one method loads one by one, starting with `absolute` and `accessibilityActions`.
- **Colours** are taken from the rows and the header Discord has just drawn, so the page fits the theme. When the theme is changed while Settings are open, ours follows only after Settings are opened again.
- **Nothing is drawn**, with one line in the log, when: the table is not found or a name is missing, a property holds another kind of value than it should, the list is laid out another way, its navigator or the pages on it are not known, or a batch cannot be read. After two bad starts in a row the page is left out for that start. `/phoecord` works in all these cases.

What stays bound to a build, and fails as above when it changes:

- the format of the batches: the version byte 1, operations 1 to 10 and 12, value tags 0 to 12, and the form of view events. What 12 does is not known: [`android-screens.md`](android-screens.md), "Operation 12";
- the first two names of the table, and that one method loads all of it in order. This form is reported for 360208; I have **not checked** it on any build, 361205 and 359024 among them (`tests/android_names.rs` with `PHOECORD_PHOENIX_ANDROID_APK` tells);
- the id `settings.row.logout`, three levels below the list, and a list that is not a virtual one;
- `GuestHost.applyOps([BI)V` and `invoke`;
- the names of three pictures (`res://ic_mana_puzzle_piece`, `ic_mana_chevron_small_right`, `ic_mana_arrow_large_left`), sizes and the switch's colours. A wrong one looks bad but breaks nothing.

### The settings of the plugins

26 of the 41 plugins have settings, and all four forms are needed for them:

| Kind | On the page |
|:--|:--|
| Yes or no | A switch |
| One of a list | A group with a line for each option, the chosen one with a full circle |
| Number | The number between a button for less and one for more: by 1 below 10, by 5 below 50, by 10 below 200, then by 50. None of these numbers declares limits; mine are those the plugins keep to in their code: 1 to 200 for the length of a random name, not below 0 for the rest |
| Text, list of texts | Only shown, with the line "Cannot be changed here yet, only in PhoeCord's config.toml" |

- **Typing is not built.** It needs the kind of view Discord types into, its properties, the events with the text, and what the keyboard and the focus want from it. None of that is in our notes, and names alone would not tell how they behave: it has to be read in the app first. `/phoecord` cannot set these either, but for the words of BlockKeywords (`/phoecord blockword`) and the keywords and servers of KeywordNotify (`/phoecord keyword`). The file is `<files>/phoecord/config.toml` in the app's private folder, which a user reaches only on a rooted phone. It is read at the start and whenever something is switched. So for most people 13 of the 16 texts stay at their defaults: AnonymiseFileNames (`consistent`, `prefix`), ClearURLs (`extra_rules`), FixEmbeds (three hosts of one's own, `customRules`), MessageLogger (`ignoreUsers`, `ignoreChannels`, `ignoreGuilds`), NoReplyMention (`user_list`, `role_list`), WriteUppercase (`skipWords`).
- **Left out**, because they do nothing here or do harm: `collapseDeleted` of MessageLogger (there are no rows of ours to fold up), `showIcon` of SilentTyping (no button at the message box yet), the two settings of GlobalBadges for other mods' badges (nothing draws those here) and the option "Custom" of the mirrors of FixEmbeds, which is nothing without its text.
- **In other words than on the desktop:** `deleteStyle` and `editHistory` of MessageLogger have two options each, since both looks of the desktop are one text here.
- **Keys and passwords** are never shown, nor that there are any, by the desktop's list of words. No plugin here has one.
- **Language:** English, like the rest of the page.

Assumed about Discord, on top of what the first page has proved: that a navigator takes a second page of ours like the first, and says the number of the page it goes back to; that two views beside each other in one row are pressed separately; and that `text` and `color` of a text change with an update, as `background` and `translateX` of a view do. Where one is wrong a page looks wrong or a press does nothing; the first page and `/phoecord` stay as they are.

### To try in an emulator

`adb logcat -s PhoeCord` beside each step.

| Step | Expected |
|:--|:--|
| Start Discord with Phoenix | `engine ready, on the bridge`, then `settings page: ready`. `no settings page: …` names what was not found |
| Open Settings (or `adb shell am start -a android.intent.action.VIEW -d discord://app/settings com.discord`) | A "PhoeCord" row at the top, under the search box; `settings page: PhoeCord is in Settings`. Otherwise a line `settings page: …, no PhoeCord in Settings` says why |
| Scroll Settings, search in them, go into one of Discord's pages and back | The row stays once and in its place, Discord's rows work |
| Press the row | The page opens: arrow and title under the status bar, every plugin of `/phoecord plugins` with a switch, on or off as there; the list scrolls to its end |
| Switch MessageLogger off, delete a message from another device | The switch moves at once; the message goes away |
| Switch it on again, restart Discord, open the page | The switch is as it was left |
| Go back by the arrow, then once more by the system's gesture and button | Settings are there each time, a second back leaves Settings |
| With the page open: open a link to a channel, a push notification, turn the screen, go to another app and return | Discord goes where it should; no crash, no page left over |
| Change the theme, open Settings again | Row and page have the new colours |
| Close and open Settings ten times | One row each time, no `Discord draws from a second thread` in the log |

The plugins' settings (5.4.1, second part), not tried yet:

| Step | Expected |
|:--|:--|
| Open the page, press the switch of MessageLogger | It switches, no page opens. A plugin without an arrow (NoTrack) still switches wherever its row is pressed |
| Press the text of MessageLogger | Its page opens: name in the header, description, then the settings; it scrolls to its end, nothing is cut off |
| "Ignore my messages" on, then delete a message of one's own from another device | The switch moves at once; the message goes away. Off again: the next one stays |
| "Edited messages": press the other option | The full circle moves to it, there is one in each group |
| "Days to keep history": less down to 0, more up to 60 | 30, 25, 20, 15, 10, 9 … 0; at 0 the minus is pale and does nothing. The number between the buttons changes with each press |
| "Ignored users (ids)" | "Empty" and the line about `config.toml`; a press does nothing |
| Back by the arrow twice, then the same with the system's button (`adb shell input keyevent 4`) | Plugin, list, Discord's settings; the list is still scrolled to where it was |
| Turn the screen, go home and return, open a link into Discord, all on a plugin's page | No crash, no page left over |
| Restart Discord, open the page again | The values are as they were left; `adb logcat -s PhoeCord` has no new `settings page:` line but `ready` and `PhoeCord is in Settings` |
| Open about 40 links to channels one after the other, then Settings | The row is there. If not, the log says which case it is: `their navigator was not seen` or `a change of them was not understood` |

Views have resource ids (`phoecord.options.message_logger` opens a plugin, `phoecord.options.back` leaves it, `phoecord.message_logger.daysToKeep.less`; `phoecord.entry`, `phoecord.no_track`, `phoecord.message_logger`, `phoecord.back`), so `adb shell uiautomator dump` finds them.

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

5.2.1 closed: `cargo check`/`clippy --tests` for `aarch64-linux-android` (fresh `target/`, nothing cached) over `phoecord-core`, `-transport`, `-plugins`, `-plugin-runtime` and `-i18n`, including every test that links the built-in plugins (`phoecord-transport/tests/upgrade_and_reload.rs`), with no custom Linker interface and no `phoecord-loader`.

- `phoecord-plugin-runtime` pulls in `wasmtime`, whose build script compiles a C helper (`helpers.c`) through `cc-rs`. `cc-rs` falls back to a plain `aarch64-linux-android-clang`, which this NDK does not provide (only versioned ones, `aarch64-linux-android29-clang` and so on): without `CC_aarch64_linux_android`/`AR_aarch64_linux_android` the build script fails before any of our own code is touched. Fixed in `.cargo/config.toml`'s `[env]` table, reusing `scripts/android-clang.sh` (the same one the linker uses) and a new `scripts/android-ar.sh`, both NDK-version-agnostic.
- With that fixed, `phoecord-core`, `-transport`, `-plugins`, `-plugin-runtime` and `-i18n` (and their tests) pass unchanged; `phoecord-bypass`, pulled in by `-transport`, does too.
- `phoecord-sigs` needed one condition in `build.rs`: `desktop_locators` is on for Android arm64 (I agreed to it, 25.12.2026). `arm64_desktop` and the desktop builds stay as they were.
- `phoecord-loader` is not meant for Android; the new crate drives the engine itself. It has to supply the folders, the settings, notifications and timers, because the shared defaults treat Android as desktop Linux.
- MessageLogger turns a delete into an update, so the way in must be able to change an event, not only drop it. On the phone it shows its text mark, not red rows, and has no entries in the message menu.

## Only a phone can tell

- Does Phoenix accept our own 204 answer to a request, and a changed event?
- Can ART's JNI table be changed, and do the rebound natives take effect?
- Does Phoenix take a changed event whose `rawLength` is no longer its length, and events of ours without `s`?
- **First of all:** is the gateway JSON on Android? The library can do ETF too.
- What do the host's checks for unexpected libraries do? Only their names were seen (`integrity_native_libs`, `unexpected_libs`).
- Does Java take our views, and does Rust draw on `wasm-guest` only (see "The settings page")?
- Does an OTA update of `libapp.so` (now that we know how one is applied and found, "Discord's own update of `libapp.so`" above) land on top of our patched split, and does it undo the `DT_NEEDED` rename?
