# The network plugins on Android (5.4.2)

Read from the code of each plugin on 26.12.2026. **Nothing here was run on Android**: what the tests cover is made-up frames through `Bridge`, on a desktop. The emulator test plan is at the end.

## The counts

[`../../PLUGINS.md`](../../PLUGINS.md) counts 41 plugins in the network layer. Two are not built in (CustomRPC is archived, TrustMeBro is not scheduled), so 39 are left:

| | Count |
|:--|--:|
| Works over the bridge as it is | 19 |
| Needs something first | 19 |
| Makes no sense on a phone | 1 |

## What a plugin has here

| Of `Host` | On Android |
|:--|:--|
| Requests and answers of the client, gateway events | yes, read and changed |
| Messages with files (`multipart/form-data`) | yes: `payload_json` is replaced in place, no other byte changes |
| `emit_dispatch` (events only this client sees), timers, `kv`, files, `config.toml`, `t` | yes |
| `setting` | the defaults, until 5.4.1 has a page for them |
| `log` | nowhere: it goes to `tracing`, which nobody reads here |
| `notify` | one line in the loader's log, with the title only. The user sees nothing |
| `rest`, `rest_files`, `fetch`, `fetch_with` | an error: there is no network behind them (`NoNetwork`) |
| `emit_send` (frames for Discord) | dropped and counted |
| `Event::Send`: what the client itself sends to the gateway | not seen. So the desktop's change of `IDENTIFY` is missing too, and `READY` leaves out the channels and roles of the servers in the client's cache (`phoecord_transport::full_ready`) |

## The table

"Sees": `req` the client's requests, `ans` the answers, `gw` gateway events, `out` what the client sends to the gateway. **On** means it is in the list of `phoecord-loader-android/src/engine.rs`.

| Plugin | Sees | Uses of `Host` | Here | Note |
|:--|:--|:--|:--|:--|
| NoTrack | req | nothing | works, **on** from the start | Its text says "analytics and crash reports". On Android the crash reports go to Sentry from Java, and AppsFlyer, Google's libraries and Mux go past the bridge too. The list of `/phoecord plugins` says so |
| AnonymiseFileNames | req | settings | works, **on** | Only files that go up by Discord's two-step upload; the names in a form stay, as on the desktop |
| AnsiColors | req | `notify`, `t` | works, **on** | When a message would get too long it is sent unchanged. The notice about it is not seen here |
| BetterGifAltText | ans, gw | nothing | works, **on** | Whether TalkBack reads it is not known |
| ClearURLs | req | settings | works, **on** | |
| FakeProfileThemes | ans | settings | works, **on** | |
| FixCodeblockGap | ans, gw | nothing | works, **on** | |
| FixEmbeds | req, ans, gw | settings; `fetch_with`, `emit_dispatch`, timers for `fixReceived` | works, **on** | Links you send. The option `fixReceived` (off by default) needs `fetch` |
| iLoveSpam | ans, gw | nothing | works, **on** | |
| ImageLink | ans, gw | nothing | works, **on** | |
| NoBlockedMessages | ans, gw | settings; `rest` for `filter_history` | works, **on** | Learns whom you block from `READY`: switched on, it starts to work after Discord is opened again, and `/phoecord toggle` says so. The option `filter_history` (off by default) needs `rest`, or a page gets short and the client may stop loading. Push notifications are Discord's and still come |
| NoProfileThemes | ans | nothing | works, **on** | |
| NoReplyMention | req, ans, gw | settings, `log` | works, **on** | As on the desktop, the @ switch of the reply bar shows ON all the same |
| NormalizeMessageLinks | req | nothing | works, **on** | |
| OnePingPerDM | req, gw | settings, `emit_dispatch` | works, **on** | Its text promises one ping. That holds while Discord is open: a push notification is made by Discord's servers. The list says so |
| SendTimestamps | req | settings, `log` | works, **on** | The time zone comes from `localtime_r`. If Android gives none, UTC is used without a word: to be checked in the emulator |
| StickerPaste | req | `emit_dispatch`, `t` | works, **on** | A held sticker lives in memory: Android closing the app drops it |
| Unindent | req | nothing | works, **on** | |
| WriteUppercase | req | settings, `t` | works, **on** | |
| BlockKeywords | ans, gw | settings, `notify`; `rest` to fill up a page | needs its options, then `rest` | Without words it does nothing. New messages need no `rest`, loaded pages do |
| TextReplace | req | settings, `log` | needs its options | Without rules it does nothing |
| FixImagesQuality | ans, gw | settings | needs its options | Its network part is the option `originalImagesInChat`, off by default. The default mode is a hook of the desktop's |
| KeywordNotify | gw | settings, `notify`, `kv`, `t` | needs its options and notifications | Also the full `READY`, for the names of servers and channels |
| RelationshipNotifier | req, gw | `notify`, `t`, settings | needs notifications | Only while the app runs: what happened while it was closed is not reported, on the desktop neither |
| GifNames | req | `kv`, `t`, settings | needs its command mended | `/phoecord gifname` runs as the plugin `commands`: the library is saved in that plugin's store, where GifNames does not look, and the answer shows the name of its text. A test keeps this (`gif_names_does_not_find_what_its_command_saved`). The code is shared, so the desktop has it too |
| FavoriteEmojiFirst | req, ans, gw | `self_id`, `log` | needs its raised scores kept in a file | It raises the scores the client gets and lowers them when the client saves. What it raised is in memory only. Android closes apps often; if the client then saves from its own cache, the raised scores would go to the account. Nothing of the bridge is missing |
| OverrideForumDefaults | ans, gw | settings | needs the full `READY` | It would change only the forums of servers the client has no cache of |
| BetterSearch | req | `request_query`, `rest` | needs `rest` | |
| CustomCommands | req | `kv`, `t`, `rest` | needs `rest` | `/phoecord tags` and a tag shown only to you work without it; sending a tag does not |
| FriendInvites | req | `rest`, `t` | needs `rest` | |
| NewGuildSettings | gw | `rest`, `kv`, timers, settings | needs `rest` | |
| SpotifyShareCommands | req, gw, out | `rest`, `t` | needs `rest` | What you hear on another device comes in `SESSIONS_REPLACE`; what this client says itself is not seen |
| ValidReply | ans, gw | `rest`, `emit_dispatch`, timers, settings | needs `rest` | Without it only replies to a message on the same page are filled |
| ValidUser | ans, gw | `rest`, `emit_dispatch`, timers, settings | needs `rest` | Without it only users seen before get their names |
| petpet | req | `rest`, `rest_files`, `fetch`, `t` | needs `rest` with files and `fetch` | |
| Dearrow | ans, gw | `fetch`, `emit_dispatch`, timers, settings | needs `fetch` | |
| MusicRichPresence | gw, out | `fetch_with`, `emit_send`, timers, settings | needs `fetch`, `emit_send`, `out` and its options | |
| VoiceRejoin | gw, out | `emit_send`, timers, `kv`, settings | needs `emit_send` and `out` | |
| GameActivityToggle | out | nothing | makes no sense | It takes "Playing" out of the presence this client sends. The desktop client finds running games, the phone has nothing to hide; what a PC sends is hidden on the PC. That a phone sends no game is my understanding, not read in the code |

MessageLogger and the command plugin are not network plugins by that table; both run here since 5.2.

## Frames to the gateway: not built

`Host::emit_send` still drops. The bridge could make the frame, but three things are missing, and one is not mine to change in this task:

- the shape of `WebSocket.sendText`: which field holds the connection, and whether the text is in the arguments or in the body. It has to be read from the app's Java;
- a call of `GuestHost.invoke` that we make ourselves, in `phoecord-loader-android/src/calls.rs`, outside the lock under which plugins run, and never from inside a call of Rust's;
- whether Java takes such a call on another thread than `wasm-guest`: plugins queue frames from a timer too.

Seeing what the client sends needs less: `Bridge::wants` and `on_invoke` get every call already, so with the first point known `IDENTIFY` and the presence can be read and changed there. That gives the full `READY` as well, so I would do it first: it opens OverrideForumDefaults and the names in KeywordNotify, and `emit_send` after it VoiceRejoin.

## Requests of our own to Discord: the ways

`Host::rest` waits for its answer, and that is the hard part here. Plugins run under one lock (`Calls::plugins`), mostly on Discord's `wasm-guest` thread, and answers come back through `nativeDispatch` on that same thread. A plugin that waits there for `@http` would wait for itself.

| | A. Phoenix's own `Networking.request` | B. A Java client through JNI (`HttpURLConnection`) | C. An HTTP client in our library |
|:--|:--|:--|:--|
| How | A frame of ours with a request number of ours; its `@http` answer is taken out of the batch before Rust sees it | Our thread calls Java and waits | Rust with its own TLS, as the desktop's proxy does |
| Headers and session | Taken from the client's last request of that account, kept in memory | The same | The same |
| Connection | The app's own `OkHttp` | Android's own, with the system's certificates and proxy | Ours; the library grows |
| Waiting | Needs work: the plugin must run on a thread of ours without the lock, and the client's request it is about is held and answered later | Simple, but the app stands still while a plugin waits on `wasm-guest` | As B |
| `fetch` to other sites | Possible, but the app's client is not meant for it | Fits well | Fits well |
| Not known yet | Whether Java takes the call from our thread, and which numbers Rust never uses | Little | Building and maintaining TLS for Android |

What I would take: **A for Discord and B for `fetch`**. In A only the plugins that ask from a timer come first (NewGuildSettings, and the late lookups of ValidReply and ValidUser): there nothing of the client's is held up. The commands and BetterSearch need a request that is answered later, which is the second step. B alone is the fastest to build, at the price of a frozen screen on a slow network.

**Not decided. I choose before anything of it is built.**

## The emulator test plan

Android emulator on the Apple Silicon Mac, the patched Discord with Phoenix, a second account on another device. Watch `adb logcat -s PhoeCord` all the time. The options are the defaults.

1. **The start.** Install over the version with 5.2.3 that has a `config.toml`: only NoTrack and MessageLogger may be on, or what was on before. `/phoecord plugins` lists 20 plugins, readable to the end.
2. **MessageLogger.** On the second device edit a message twice, then delete another. In the emulator leave the channel, open it again: the earlier versions and "Deleted" are still there. Close the app and open it: the kept messages are gone (`keepAcrossRestarts` is off), and nothing is shown twice. Edit a message of your own that has lines under it: the lines must not go out with it.
3. **Text you send.** Switch on ClearURLs, NormalizeMessageLinks, Unindent, AnsiColors, WriteUppercase, FixEmbeds, one at a time. Send and then edit: `https://example.com/?utm_source=a&b=1`; a `canary.discord.com` message link; an indented code block; an `ansi` block with `[0;31mred`; `hello. you`; a link to a post on X. Look at the result on the **second device**. Send each once more with a picture attached: text changed, picture whole.
4. **SendTimestamps.** Set the emulator to a time zone far from UTC, start Discord, send `` `12:30` ``: it must say 12:30 there. Change the time zone while Discord runs and send again.
5. **AnonymiseFileNames.** Send a picture, a video and a file with a spoiler mark. On the second device the names are random, the endings stay, the spoiler stays one.
6. **NoReplyMention.** Reply to the second account in a channel: no ping there.
7. **StickerPaste.** Pick a sticker: nothing goes out, a notice shows, no grey copy of the sticker stays. Send a text: it has the sticker, the notice is gone.
8. **NoBlockedMessages.** Block the second account, switch the plugin on: `/phoecord toggle` asks for a restart. After it a message of that account in a shared server does not appear. Unblock: the next one does.
9. **OnePingPerDM.** With Discord open on another channel, three DMs from the second account: one sound. Read them: the bells of the quiet ones go.
10. **What you see.** ImageLink: a bare link to a picture stays visible. FixCodeblockGap: text right under a code block. BetterGifAltText: TalkBack on an uploaded GIF. FakeProfileThemes and NoProfileThemes: a profile with colours in the bio, first with one, then with the other. iLoveSpam needs an account Discord marks as a spammer: only look that chats load as before.
11. **All 20 on together.** Ten minutes of normal use: scrolling a busy server, sending, a call, the app in the background and back. No crash, no message that hangs grey, no visible slowdown. Then `adb shell am crash com.discord` twice right after a start: at the third start all are off, and `/phoecord toggle` brings one back.
