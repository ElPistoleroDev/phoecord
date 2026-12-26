# 359024 live in an emulator (5.1.4)

The first run of PhoeCord's loader inside Discord Phoenix on Android, 26.12.2026. Discord 359.24 Stable (`versionCode` 359024) from the Play Store, patched with `phoecord-android-patcher`, in an Android 15 emulator (API 35, arm64-v8a, Google Play image) on an Apple Silicon Mac, which runs the ARM code directly. The account has Nitro and Phoenix was switched on in the settings.

## What was seen

| Question | Answer |
|:--|:--|
| Does the patched set install | Yes: `base.apk` and three splits, one V2 certificate, aligned to 16 KB |
| Signed out | The old client reaches the sign-in screen. Neither `libapp.so` nor `libpcl.so` is loaded, as expected |
| Does Phoenix start | Yes, its first screen 729 ms after the start |
| Loader | `alive` about 0.5 s after the process starts; `engine ready, on the bridge` 28 ms later |
| NoTrack | Answers `/science` itself, 8 requests in the first minute and a half |
| Gateway | JSON. Discord takes the changed batches |
| MessageLogger | Two messages deleted from another device stay in the chat, marked "Deleted" with the time |
| Crashes | None from `DEBUG`, `AndroidRuntime` or `libc` in about three minutes |

## The switches (5.2.3)

A second session in the same emulator, 26.12.2026, in a private channel:

| Question | Answer |
|:--|:--|
| Is the command there | Yes: typing `/` lists `/phoecord plugins` and `/phoecord toggle` under "PhoeCord" |
| The reply | Only the user sees it, and it can be dismissed |
| `/phoecord toggle` | Takes effect at once: with MessageLogger off a deleted message goes without a trace, switched on again the next one stays, marked "Deleted" |
| After a restart | The switches are as they were left |
| Two crashes in a row (`am crash`) | At the third start the log says "two bad starts in a row: all plugins are off", and the list shows it |

**Discord has a guard of its own.** After the same two crashes it went back to its old client by itself (`PhoenixCrashTakeover`) and stayed there, start after start. Our loader does not run there, so nothing of PhoeCord shows and the log has no `alive` line. Settings, Phoenix, "Switch to Phoenix" brings it back. In a check of crashes look there first; for users it belongs in the FAQ (5.4.7): "PhoeCord is gone after a crash".

## The settings page (5.4.1) and requests of plugins (5.4.2)

The same emulator and Discord, 26.12.2026:

| Question | Answer |
|:--|:--|
| The row in Settings | There, in the look of Discord's own rows |
| The page | Nothing cut off, scrolls, turns with the screen |
| A switch | Moves at once, `/phoecord plugins` agrees, kept after a restart |
| Back | The arrow and the system's button work. The swipe from the edge could not be tried: `adb shell input swipe` makes no back gesture there |
| Home and return | No crash; Discord comes back to the list of settings instead of our page |
| A link into Discord with the page open | No crash |
| ValidUser asks Discord | Two requests sent, two batches with answers. Whether the name on the screen changed could not be told: the number belonged to a real account |

Once, on the way back to the list of settings, the log said "the pages under Settings are not known, no PhoeCord in Settings". Then the row is missing until Settings are drawn anew; `/phoecord` works all the same.

**What I found for that line** (read and tested, not seen again live): only 16 navigators were remembered, and the second lowest number was forgotten first, even when Settings stood on it. Every screen a link opens may bring navigators of its own. After that a change of its pages told nothing any more, and the line was this one, word for word. Now 32 are remembered and the one that has not changed for longest goes; a number used again for another view is no navigator any more. The line also says now which of two cases it is: `their navigator was not seen` or `a change of them was not understood`. When the pages really are not known, the row stays out: without them our page could only be put in place of Discord's.

## Not checked

- The history of edited messages.
- Whether the start is slower than without the loader: there was no run to compare with.
- A longer session, push notifications, calls, Discord's own update of `libapp.so`, phones and their makers' changes to Android.

## Practical notes

- This run was signed with the SDK's `zipalign` and `apksigner`. Since 5.4.4 the patcher aligns and signs by itself and needs neither the SDK nor Java.
- A key made before 5.4.4 goes on working, so the next patch installs as an update: the patcher reads the file `keytool` made. Only one made with Java 8 still needs `apksigner`, found on `PATH` or through `ANDROID_HOME`.
- Keep `android-signing.jks`. With another key Android refuses the update, and Discord has to be uninstalled and signed in to again.
- `apksigner verify` on a split needs `--min-sdk-version 24`: a split does not name one, and without it the check asks for a V1 signature.
