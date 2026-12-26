# The network plugins on Android (5.4.2)

Read from the code of each plugin on 26.12.2026. **Nothing here was run on Android**: what the tests cover is made-up frames through `Bridge`, on a desktop. The emulator test plan is at the end.

## The counts

[`../../PLUGINS.md`](../../PLUGINS.md) counts 41 plugins in the network layer. Two are not built in (CustomRPC is archived, TrustMeBro is not scheduled), so 39 are left:

| | Count |
|:--|--:|
| Works over the bridge | 32 |
| Needs something first | 6 |
| Makes no sense on a phone | 1 |

## What a plugin has here

| Of `Host` | On Android |
|:--|:--|
| Requests and answers of the client, gateway events | yes, read and changed |
| Messages with files (`multipart/form-data`) | yes: `payload_json` is replaced in place, no other byte changes |
| `emit_dispatch` (events only this client sees), timers, `kv`, files, `config.toml`, `t` | yes |
| `setting` | what is set on PhoeCord's page in Discord's settings (5.4.1), else the default. Texts and lists can only be read there: they come from `config.toml` |
| `log` | nowhere: it goes to `tracing`, which nobody reads here |
| `notify` | a notification of Android's, in a channel of its own ("Notices") |
| `rest` | from a timer of a plugin that asks, and in a request or page that is held for the plugin ("Answered later"); from any other event an error at once ("Requests of our own to Discord") |
| `fetch`, `fetch_with` | from the same places, by the desktop's rules ("Other sites") |
| `rest_files` | an error |
| `emit_send` (frames for Discord) | dropped and counted |
| `Event::Send`: what the client itself sends to the gateway | not seen. So the desktop's change of `IDENTIFY` is missing too, and `READY` leaves out the channels and roles of the servers in the client's cache (`phoecord_transport::full_ready`) |

## The table

"Sees": `req` the client's requests, `ans` the answers, `gw` gateway events, `out` what the client sends to the gateway. **On** means it is in the list of `phoecord-loader-android/src/engine.rs`.

| Plugin | Sees | Uses of `Host` | Here | Note |
|:--|:--|:--|:--|:--|
| NoTrack | req | nothing | works, **on** from the start | Its text says "analytics and crash reports". On Android the crash reports go to Sentry from Java, and AppsFlyer, Google's libraries and Mux go past the bridge too. The list of `/phoecord plugins` says so |
| AnonymiseFileNames | req | settings | works, **on** | Only files that go up by Discord's two-step upload; the names in a form stay, as on the desktop |
| AnsiColors | req | `notify`, `t` | works, **on** | When a message would get too long it is sent unchanged, and a notice says so |
| BetterGifAltText | ans, gw | nothing | works, **on** | Whether TalkBack reads it is not known |
| ClearURLs | req | settings | works, **on** | |
| FakeProfileThemes | ans | settings | works, **on** | |
| FixCodeblockGap | ans, gw | nothing | works, **on** | |
| FixEmbeds | req, ans, gw | settings; `fetch_with`, `emit_dispatch`, timers for `fixReceived` | works, **on** | Links you send. The option `fixReceived` (off by default) puts previews on messages you receive, a moment later; the site then learns the links and the phone's address |
| iLoveSpam | ans, gw | nothing | works, **on** | |
| ImageLink | ans, gw | nothing | works, **on** | |
| NoBlockedMessages | ans, gw | settings; `rest` for `filter_history` | works, **on** | Learns whom you block from `READY`: switched on, it starts to work after Discord is opened again, and `/phoecord toggle` says so. With the option `filter_history` (off by default) a full page that loses a message is held and filled up. Push notifications are Discord's and still come |
| NoProfileThemes | ans | nothing | works, **on** | |
| NoReplyMention | req, ans, gw | settings, `log` | works, **on** | As on the desktop, the @ switch of the reply bar shows ON all the same |
| NormalizeMessageLinks | req | nothing | works, **on** | |
| OnePingPerDM | req, gw | settings, `emit_dispatch` | works, **on** | Its text promises one ping. That holds while Discord is open: a push notification is made by Discord's servers. The list says so |
| SendTimestamps | req | settings, `log` | works, **on** | The time zone comes from `localtime_r`. If Android gives none, UTC is used without a word: to be checked in the emulator |
| StickerPaste | req | `emit_dispatch`, `t` | works, **on** | A held sticker lives in memory: Android closing the app drops it |
| Unindent | req | nothing | works, **on** | |
| WriteUppercase | req | settings, `t` | works, **on** | |
| BlockKeywords | ans, gw | settings, `notify`; `rest` to fill up a page | works, **on** | Without words it does nothing. They cannot be typed on the settings page yet, so `/phoecord blockword action:add word:…` keeps the list; the desktop does not have this command. Push notifications still come |
| TextReplace | req | settings, `log` | needs its options | Without rules it does nothing |
| FixImagesQuality | ans, gw | settings | works, **on** | Does something only with its option `originalImagesInChat`, which its text says. The default mode of the desktop is a hook of the desktop's. Whether Android shows a picture from `cdn.discordapp.com` as it does one from the proxy has to be seen live |
| KeywordNotify | req, gw | settings, `notify`, `kv`, `t` | works, **on** | Only while Discord runs and is connected. Keywords and servers cannot be typed on the settings page yet, so `/phoecord keyword` keeps them; the desktop does not list this command. Without the full `READY` the notice says "server 123" and leaves the channel out, until an event brings the names |
| RelationshipNotifier | req, gw | `notify`, `t`, settings | works, **on** | Only while Discord runs and is connected: what happened while it was closed is not reported, on the desktop neither. Friends and groups have their names from `READY`, so `/phoecord toggle` asks to open Discord again. A server may be named by its number only |
| GifNames | req | `kv`, `t`, settings | works, **on** | `/phoecord gifname` keeps the list of names. With the plugin off the command only says so |
| FavoriteEmojiFirst | req, ans, gw | `self_id`, `log` | needs its raised scores kept in a file | It raises the scores the client gets and lowers them when the client saves. What it raised is in memory only. Android closes apps often; if the client then saves from its own cache, the raised scores would go to the account. Nothing of the bridge is missing |
| OverrideForumDefaults | ans, gw | settings | needs the full `READY` | It would change only the forums of servers the client has no cache of |
| BetterSearch | req | `request_query`, `rest` | works, **on** | A search by tabs, which seems to be the only one of the app, is changed at once; a plain one is held until Discord has answered the better one ("Routes the app may not use"). The filters are typed; the search box does not offer them |
| CustomCommands | req | `kv`, `t`, `rest` | works, **on** | `/phoecord tags` and `/phoecord tag` are held |
| FriendInvites | req | `rest`, `t` | works, **on** | Its three commands are held. What the client itself sends to make an invite is not known, `{}` is assumed, as on the desktop |
| NewGuildSettings | gw | `rest`, `kv`, timers, settings | works, **on** | Knows the servers you are in from `READY`: switched on, it starts to work after Discord is opened again, and `/phoecord toggle` says so. A request that fails is not repeated, as on the desktop. `/phoecord newguildsettings` is not there |
| SpotifyShareCommands | req, gw, out | `rest`, `t` | works, **on** | Knows what you hear from `SESSIONS_REPLACE` only, not from what this client says itself: after a start it waits for the next one, at a change of the track |
| ValidReply | ans, gw | `rest`, `emit_dispatch`, timers, settings | works, **on** | On a loaded page the replies are filled a moment after it is shown, three at most, as on the desktop |
| ValidUser | ans, gw | `rest`, `emit_dispatch`, timers, settings | works, **on** | On a loaded page the names come a moment after it is shown |
| Translate | the menu of a message | `fetch_with`, `rest`, `t`, settings | works, **on** (5.4.3) | Only its entry "Translate message"; the answer is a message only you see. Google gets the text. Translating what you send stays off: a request cannot wait for another site. The languages are changed in `config.toml` |
| ViewRaw | the menu of a message | `rest`, `t`, settings | works, **on** (5.4.3) | Only its entry; the answer is a message only you see, so the clipboard is not needed |
| CopyFileContents | the menu of a message | `rest`, `fetch_with`, the clipboard | needs a `set_copier` | `ClipboardManager.setPrimaryClip` is a public method of a service, as the notifications of `notices.rs` are; not built. Of several files it would take the first, there is no window to choose in |
| petpet | req | `rest`, `rest_files`, `fetch`, `t` | needs `rest` with files | The rest is there now |
| Dearrow | ans, gw | `fetch`, `emit_dispatch`, timers, settings | works, **on** | A page does not wait for it: the titles come a moment later. The site learns the ids of the videos and the phone's address |
| MusicRichPresence | gw, out | `fetch_with`, `emit_send`, timers, settings | needs `emit_send`, `out` and a way to type its options | |
| VoiceRejoin | gw, out | `emit_send`, timers, `kv`, settings | needs `emit_send` and `out` | |
| GameActivityToggle | out | nothing | makes no sense | It takes "Playing" out of the presence this client sends. The desktop client finds running games, the phone has nothing to hide; what a PC sends is hidden on the PC. That a phone sends no game is my understanding, not read in the code |

MessageLogger and the command plugin are not network plugins by that table; both run here since 5.2. Neither is GlobalBadges, which is on from the start and works here without its drawn part: [`android-badges.md`](android-badges.md). Two more are counted elsewhere since they have a button on the desktop, but do their work in requests:

| Plugin | Sees | Here | Note |
|:--|:--|:--|:--|
| SilentTyping | req | works, **on** | `POST /channels/{id}/typing` is answered with 204 and no body, which is what Discord says itself. NoTrack answers `/science` the same way, and in the emulator nothing was repeated. If the answer cannot be queued the request goes out, as for every plugin: then the typing shows once. In a channel with slow mode Discord may answer with the time left instead; that is lost, as on the desktop. No button at the message box yet |
| SilentMessageToggle | req | works, **on** | The flag `1 << 12` on `POST /channels/{id}/messages`, with files too. `/phoecord silent` for the next message, the option `always_silent` for all. The switch lives in memory: when Android closes the app, it is off. No button yet |

That Android asks for typing on this route is not seen yet: Phoenix's Rust is the desktop's, and there it is this one.

## Frames to the gateway: not built

`Host::emit_send` still drops. The bridge could make the frame, but three things are missing, and one is not mine to change in this task:

- the shape of `WebSocket.sendText`: which field holds the connection, and whether the text is in the arguments or in the body. It has to be read from the app's Java;
- a call of `GuestHost.invoke` that we make ourselves, in `phoecord-loader-android/src/calls.rs`, outside the lock under which plugins run, and never from inside a call of Rust's;
- whether Java takes such a call on another thread than `wasm-guest`: plugins queue frames from a timer too.

Seeing what the client sends needs less: `Bridge::wants` and `on_invoke` get every call already, so with the first point known `IDENTIFY` and the presence can be read and changed there. That gives the full `READY` as well, so I would do it first: it opens OverrideForumDefaults and the names in KeywordNotify and RelationshipNotifier, and `emit_send` after it VoiceRejoin.

## Requests of our own to Discord

I chose Phoenix's own `Networking.request` for `Host::rest` (the other ways were a Java client through JNI and an HTTP client in our library). The connection, its certificates and its proxy are the app's, and nothing is added to the library. `fetch` to other sites goes another way ("Other sites").

`Host::rest` waits for its answer. The answer arrives through `nativeDispatch` on `wasm-guest`, and most plugin events run on that same thread, so the rule everything else follows is: **no wait on a thread of Discord's, and no wait with a lock of ours.**

### Which events may ask

| Event | Thread | Lock (`Calls::order`) | `rest` |
|:--|:--|:--|:--|
| Requests, answers, gateway events | the caller's, mostly `wasm-guest` | held | refused at once |
| Requests and pages held for a plugin ("Answered later") | `phoecord-asks` | **not held** | waits |
| Timers of plugins that never ask | `phoecord` | held | refused at once |
| Timers of the plugins that ask (`engine.rs`, `asks`), and every timer of `late.rs` | `phoecord-asks` | **not held** | waits |

- Only the thread `phoecord-asks` can wait. It says so itself, in a thread-local; everywhere else `rest` gives `only a timer can wait for Discord's answer on Android`. That is said before the plugin's budget of calls is touched, so a refusal costs the plugin nothing.
- That thread runs one timer after the other. Plugins already bear a timer beside a gateway event: on the desktop the two run on different threads as well.
- What a timer queues is put away under the lock after it has ended, as for the other thread.

### The way of one request

1. `net_rules::NetState::begin_rest` checks route, method, limits and session, as on the desktop. The session comes from the client's own requests on the bridge, in memory only.
2. The request is put into a list with a number of ours, and `turnFailed()` asks the guest for a turn.
3. At the end of the next `nativeDispatch` of that guest, on Discord's thread and outside any call of Rust's, we call `GuestHost.invoke` with the frame, as the settings page does with its drawing. So it is not necessary to know whether Java takes the call from another thread. Our own hook does not see it: plugins do not get each other's requests, as on the desktop.
4. `phoecord-asks` sleeps on a condition variable meanwhile.
5. The `@http` with our number is taken out of its batch before plugins or Rust see it, and before `Calls::order` is taken. A batch with nothing else in it does not reach Rust at all.
6. `end_rest` learns the limits; a 401 clears the session.

### The frame

Our request repeats one of the client's. The fields we do not know are copied from its newest API request of the same account (one with a body for one with a body, if there was one); the number, the method, the URL and the headers are ours. The headers are those the desktop sends: `authorization`, `net_rules::KEPT` and `content-type` with a body. Before the client's first request with a token there is no session and `rest` says so.

### What can go wrong

| Case | What happens |
|:--|:--|
| No answer | 15 s (`net_rules::TIMEOUT`) from the call of `rest` to the last byte, the wait for the turn included. All requests of one timer event together get 30 s, after that each fails at once, so one plugin cannot hold up the others for minutes |
| Discord in the background, no turn comes | The same limit. A request that was not sent by then is taken off the list and never sent |
| An answer after the limit | Its number is remembered, so it is still taken out and thrown away |
| The guest is destroyed | Its requests end at once with an error; `nativeDestroy` waits for nobody |
| The turn is refused, or Java throws at `invoke` | An error at once |
| No network | Java's status 0 is an error, without Java's text |
| Two guests | Each request belongs to one guest (the newest that sent something as this account). Numbers, turns and answers are looked up by guest |
| Our number and Rust's | Ours go up from `0x4000_0000` and jump half the range away when Rust's newest comes near. If Rust all the same uses the number of a request of ours that is still open, Rust's request does not go out: it gets status 0, a failed connection, and can try again |
| A plugin that is switched off while it waits | Its answer comes, its later timers do not |
| A plugin that panics | As anywhere: it is off for the session, the thread goes on |

**Locks.** The list of requests has a lock of its own, a leaf: nobody takes another one, calls a plugin, Java or Rust with it. The waiting thread holds no lock of ours. What is left is a lock *inside a plugin*: one that calls `rest` with its own state locked would stop Discord's thread at its next event. The three plugins below ask without it, and a test sends them an event while their request is open.

### What it opens

- **NewGuildSettings** asks from a timer only: works as it is. It knows which servers are new from `READY`, so it starts to work after Discord is opened again.
- **ValidUser** and **ValidReply** ask from a timer for new messages. For a loaded page the desktop asks while the page waits, which is refused here, so there the page goes on as it is and the message is mended a moment later, like a new one. That is a small change in both plugins, taken only when `rest` answers with the refusal above.
- What has to ask before its event goes on: "Answered later" below.

### To be looked up in the app

Nothing here could be checked against the app's Java. The code does not need the answers to run, but it is a guess where they differ:

1. **All fields of the arguments of `Networking.request`.** We read `id`, `method`, `url`, `headers` and copy the rest. Is one of the rest about this one request (a length, a file to upload, "send the answer in pieces")? Is one needed only when there is a body?
2. **The list of response headers** a request asks for: which field, and does the client ask for `retry-after` and `x-ratelimit-*`? Without them we know a limit only from a 429's body.
3. **`@http`:** one event per request, or several? Which fields has a failed one? We wait for the first with a `status` and throw the others away.
4. **The number:** does Java accept every number up to `0x7fff_ffff`, and does it keep the open requests per `GuestHost`? How does Rust count its own?
5. **What `invoke` returns** when Java does not take a request: an exception, or a direct reply (kind 2)? A reply is ignored now, and the request runs into its time limit.

## Notices

`Host::notify` makes a real Android notification: channel "PhoeCord" (`phoecord`), title, text (a long one unfolds), and a tap opens Discord as its icon does. The code is `phoecord-loader-android/src/notices.rs`.

I weighed three ways:

| Way | Why, or why not |
|:--|:--|
| **A notification** | Chosen. It is seen in and outside Discord, stays until it is read, and the user can silence it by itself in Android's settings. It needs public classes of the SDK only |
| A toast | Gone after a few seconds, two lines at most, and needs a thread with a `Looper` |
| A message only this client sees (`emit_dispatch`) | Has to stand in some channel: `Host::notify` names none, and the user sees it only when that one is open |

- **Threads.** Plugins speak on Discord's thread, with `Calls::order` held. There the notice only goes into a queue; a thread of ours, `phoecord-notes`, talks to Android. `NotificationManager` may be called from any thread.
- **Limits.** 5 a minute for a plugin, as on the desktop, and 10 a minute for all together. Ten of ours stand in the shade at most, then the oldest is replaced: Android keeps 50 for the whole app. Titles are cut at 200 characters, texts at 1000. What is too much is counted in the log.
- **Permission.** Discord's own: `areNotificationsEnabled()` is asked before each. Without it nothing is shown, with one line in the log. We never ask the user for it.
- **The channel** is made anew before each notice, which does nothing when it is there: apps like to delete channels they do not know. Its importance is high, so a notice also shows on top of an open Discord; what the user changes there stays.
- **The icon** is Android's own `stat_notify_chat`. With an icon that is not found Android ends the app, so I guess none of Discord's.
- **Beside Discord's own:** our tag, our numbers and our request code cannot meet Discord's notifications.
- **Failures.** Each JNI call clears its exception; the notice is lost, one line in the log names the step, the same one not twice in a row. Without the launch intent the notice comes, only a tap does nothing. The log never has a title or a text.

**Checked** on a desktop only: the calls against a table of the SDK's own method list in which each call fails in turn, and once by hand in a real Java with `-Xcheck:jni` and stand-ins for Android's classes. **Not seen on Android yet.**

**Known gaps.** A tap opens Discord, not the message: `Host::notify` has no link (`/phoecord keywords` lists the matches with links). The notices of a message that Discord notifies about too come twice. If Discord clears all its notifications when it is opened, ours go as well.

## Other sites

`Host::fetch` and `fetch_with` go out from `phoecord-asks` with a client of our own, `ureq` with `rustls` as in the desktop's loader. Not over `Networking.request`: that is Discord's connection, and what Java adds to its requests is not known.

- **Rules** (`net_rules`, the desktop's): HTTPS on port 443 to the hosts the plugin's manifest names or the user has allowed in `config.toml` (`fetch_hosts`), no credentials in the address or the headers, 1 MB out and 16 MB in, 15 s in all and never past the time limit of the event. No redirects, no cookies, nothing of Discord's session, `PhoeCord/<version>` as the user agent.
- **Where:** only where `rest` may wait. Elsewhere it is refused with the same words, and a plugin that knows them (`late::asks_later`) comes back with a timer.
- **Certificates** are Mozilla's list, built in (`webpki-roots`). Android's store is not asked, so no Java is needed, and a certificate the user has installed does not count. The list is as old as our build.
- **Cryptography** is `ring`, not the `aws-lc` that `ureq` takes by itself: it is smaller, and `phoecord-proxy` uses it already. `rustls` calls it deprecated since it has no post-quantum key exchange; the connections are ordinary TLS 1.3 and 1.2.
- **Size:** `libpcl.so` (release, stripped) grows from 8.56 to 10.37 MB, 3.49 to 4.41 MB when packed, measured on CI with the NDK on 26.12.2026. What is held adds 0.16 MB to the 8.40 MB before.
- **Not done:** a proxy set in Android is not used. A VPN is, since it takes all of the app's connections.

One thread does it all: while a site is slow, held searches and pages wait behind it, up to their own limit. Dearrow leaves its site alone for five minutes after one failure, FixEmbeds a mirror for as long as it says.

## Answered later

Some plugins have to ask Discord *inside* an event: BetterSearch gives the client Discord's answer to another search, three plugins show the result of a request as the answer to a slash command, and a page of history that lost messages has to be filled up before the client sees it. On Android those events come on `wasm-guest`, which also brings the answer the plugin would wait for. So the request, or the page, is **held back**, the plugin runs on `phoecord-asks`, and then it goes on.

### What is held

`Plugin::waits` says of one request or answer whether the plugin will ask Discord because of it; the default is no. It is asked on Discord's thread and must not wait itself. So only these are held, and only with their plugin on:

| Plugin | Held |
|:--|:--|
| BetterSearch | a plain message search (`GET …/messages/search`) with one of its filters in the text; a search by tabs is changed and not held |
| FriendInvites, CustomCommands, SpotifyShareCommands | a call of one of its own `/phoecord` commands |
| NoBlockedMessages with `filter_history`, BlockKeywords | a full page of history that loses a message to them (not one loaded around a message, which is never filled up) |

Everything else runs as before, on Discord's thread.

### The way of a request

1. `on_invoke` learns from it what it always does (session, form of a request), sees that a plugin will wait, and puts the frame away with its number, its guest and a deadline. `invoke` returns null, as for every request, and Java hears nothing yet.
2. `phoecord-asks` runs the plugins on it, all of them in their order, as `on_invoke` would. `rest` works there. Held items go before timers, one after the other in the order they came.
3. What came out is put away under `Calls::order`, like everything plugins say. A request that goes on (changed or not) is given to Java at the end of the next `nativeDispatch` of its guest, the way requests of our own go. A plugin's answer becomes an `@http` for Rust, behind the events the plugin queued.

### The way of a page

1. `on_dispatch` finds the `@http`, sees that a plugin will wait, and cuts the event out of its batch. The rest of the batch goes on in its order.
2. As above. The page then reaches Rust in a batch of its own.
3. **Events that pass it.** While a page is held, gateway events of its channel go on. A message deleted meanwhile would be brought back by the older page, a new one would be missing on it. So the bridge remembers these events as the client got them. New messages are put on the page if it is the newest one (without `before`, `after` or `around`), the oldest of a full page making room. Deletions and edits are repeated right behind the page, where they change nothing the second time.
4. A second `@http` with the same number while the first is held waits behind it.

### The rules

| Case | What happens |
|:--|:--|
| Time limit | 10 s from the moment it is held, queueing included. Then the thread of the other timers (`phoecord`) lets the client's own request, or Discord's own page, go on unchanged. What the plugin still says about it is thrown away |
| The plugin's requests | They end 1 s before that, so that a command can still say it did not work |
| Too many | 16 at once for a guest, pages up to 8 MB. One more is not held: its plugin runs at once and is refused by `rest`, as before |
| `phoecord-asks` could not be started | Nothing is held |
| The guest is destroyed | What is held for it is dropped. Nothing of it reaches a later guest with the same number, and a plugin that still runs on it cannot ask any more: its request would go out by another guest of the same account |
| Rust uses the number again | It has given the old request up: that one is dropped |
| Java refuses the request (throws) | Rust gets status 0, a failed connection |
| No turn comes (`turnFailed` throws), no memory for the array | It stays and goes with the next `nativeDispatch` |
| The batch without the page cannot be made | The batch goes as it came, and the page is not held |
| A plugin is switched off meanwhile | It does not run, the request or page goes on |
| A plugin panics | It is off for the session, the others run on |

**Two at once.** Plugins on `phoecord-asks` run beside those on Discord's thread, as asking timers do. All commands of one plugin are held, `/phoecord tags` too, since they share one place for their answer.

### Routes the app may not use

The first run in the emulator (359024): Dearrow works, so HTTPS from inside the app does too. BetterSearch did nothing with `slop:3 hello`, and no request was held. It knew `GET …/messages/search` only, and the app searches by tabs. **The second run, with the route added: BetterSearch works**, in a server and in a private chat. FriendInvites, CustomCommands and BlockKeywords work as well.

| What a plugin rests on | What is known | Seen on Android |
|:--|:--|:--|
| BetterSearch: `POST /guilds/{id}`, `/channels/{id}` or `/users/@me` + `/messages/search/tabs` | The community's API documentation (docs.discord.food, "Search Guild Messages by Tab") has the method, the route and every field; Phoenix 2.0.102223 for Windows, read and not run, agrees | **yes**, the log says `changed by a plugin`, and results come. The app sends `{tabs {files, links, media {content, cursor null, has [text], limit, sort_by, sort_order}, messages {content, cursor, limit, sort_by, sort_order}, pins {…, pinned bool}}, track_exact_total_hits bool}` |
| BlockKeywords, NoBlockedMessages, FixImagesQuality, Dearrow: `GET /channels/{id}/messages` | Phoenix for Windows has this route with `limit`, `before`, `after`, `around` and `preload` | BlockKeywords and Dearrow work; NoBlockedMessages with `filter_history` and FixImagesQuality were not tried |
| The same and more: `MESSAGE_CREATE`, `MESSAGE_UPDATE` | | yes, MessageLogger and Dearrow |
| Every plugin that reads or changes a page of messages: `POST /channels/preload-messages`, the last message of each private channel | The documentation: a body `{"channel_ids": […]}`, up to 100, and a list of messages as the answer. Phoenix for Windows has the route ("Preloaded messages" below) | no |
| FixImagesQuality: `proxy_url` of a picture may name `cdn.discordapp.com` | Phoenix for Windows knows both hosts; which field the app loads a picture from is not known | no |
| FriendInvites, CustomCommands, SpotifyShareCommands, `/phoecord blockword`: `POST /interactions` and the list of commands, a request held until the plugin has its answer | | yes; SpotifyShareCommands itself was not tried |
| FriendInvites: `GET`, `POST`, `DELETE /users/@me/invites`, sent by us and not by the app | The documentation has all three. The one field of the `POST`, `code`, may be left out | yes |

**The log tells the form of a search.** For each form of a request with `/messages/search…` the log has one line, with or without BetterSearch: the method, the route with `?` for ids, the names of the fields and the kind of each, never what is in them, and what became of it. For example `a message search: POST /guilds/?/messages/search/tabs, body {tabs {messages {content text, limit number}}}: changed by a plugin`.

**Preloaded messages.** `POST /channels/preload-messages` gives the client the last message of each private channel it names, without opening one. Until 26.12.2026 no plugin of ours knew it, on the desktop neither, so a message that BlockKeywords hides could still be the last one of a private chat. Now each plugin that reads or changes a page of messages does the same with these (`route::lists_messages`, and a test that no plugin is forgotten), with three differences, because they are no page of one channel and nobody has opened those channels:

- a hidden message leaves the list and nothing takes its place;
- MessageLogger writes the earlier versions of a message under it, but puts no deleted message among them;
- Dearrow, FixEmbeds, MessageLinkEmbeds, ValidReply and ValidUser put in what they know already and ask nobody.

An answer of any other form than a list of whole messages goes to the client as it is, and no plugin sees it. The log tells the form of the request and, once for each outcome, of the answer: `preloaded messages: POST /channels/preload-messages, body {channel_ids [text]}: goes as it is`, then `preloaded messages, the answer: [{author, channel_id, content, id, …}], known: changed by a plugin`. With `not known` there, or with no line at all after a start, I need to hear of it.

What the client shows for a private chat whose last message was hidden is not known. `READY` and other gateway events may carry last messages as well (Phoenix for Windows knows a field `last_messages`); no plugin reads those.

### Assumed about Discord

1. A request may stay without an answer for up to 10 s. Whether Rust has a shorter limit of its own is not known.
2. A search takes Discord's answer without its headers: a plugin's `@http` has a number, a status and a body only. For `/science` and slash commands (204, no body) this works live.
3. Rust gives a request up, if it can, by another call that we do not know. For a held one Java would not know the number, and the request would still go out later.
4. A message from the gateway may stand on a page. MessageLogger already puts such messages back.

## The emulator test plan

Android emulator on the Apple Silicon Mac, the patched Discord with Phoenix, a second account on another device. Watch `adb logcat -s PhoeCord` all the time. The options are the defaults.

1. **The start.** Install over the version with 5.2.3 that has a `config.toml`: only NoTrack, GlobalBadges and MessageLogger may be on, or what was on before. `/phoecord plugins` lists 41 plugins, readable to the end.
2. **MessageLogger.** On the second device edit a message twice, then delete another. In the emulator leave the channel, open it again: the earlier versions and "Deleted" are still there. Close the app and open it: the kept messages are gone (`keepAcrossRestarts` is off), and nothing is shown twice. Edit a message of your own that has lines under it: the lines must not go out with it.
3. **Text you send.** Switch on ClearURLs, NormalizeMessageLinks, Unindent, AnsiColors, WriteUppercase, FixEmbeds, one at a time. Send and then edit: `https://example.com/?utm_source=a&b=1`; a `canary.discord.com` message link; an indented code block; an `ansi` block with `[0;31mred`; `hello. you`; a link to a post on X. Look at the result on the **second device**. Send each once more with a picture attached: text changed, picture whole.
4. **SendTimestamps.** Set the emulator to a time zone far from UTC, start Discord, send `` `12:30` ``: it must say 12:30 there. Change the time zone while Discord runs and send again.
   **GifNames.** Switch it on, `/phoecord gifname action:save name:cat url:` with a link to a GIF, send `look :cat:`: the second device gets the link with its GIF. Restart Discord and send `:cat:` again. A custom emoji stays an emoji.
5. **AnonymiseFileNames.** Send a picture, a video and a file with a spoiler mark. On the second device the names are random, the endings stay, the spoiler stays one.
6. **NoReplyMention.** Reply to the second account in a channel: no ping there.
7. **StickerPaste.** Pick a sticker: nothing goes out, a notice shows, no grey copy of the sticker stays. Send a text: it has the sticker, the notice is gone.
8. **NoBlockedMessages.** Block the second account, switch the plugin on: `/phoecord toggle` asks for a restart. After it a message of that account in a shared server does not appear. Unblock: the next one does.
9. **OnePingPerDM.** With Discord open on another channel, three DMs from the second account: one sound. Read them: the bells of the quiet ones go.
10. **What you see.** ImageLink: a bare link to a picture stays visible. FixCodeblockGap: text right under a code block. BetterGifAltText: TalkBack on an uploaded GIF. FakeProfileThemes and NoProfileThemes: a profile with colours in the bio, first with one, then with the other. iLoveSpam needs an account Discord marks as a spammer: only look that chats load as before.
11. **Requests of plugins.** Watch the log: `plugin requests sent` and, soon after each, `batches with answers for plugins`. The first without the second means that Java answers in another way than I think, `plugin requests Java did not take` that it refuses the frame.
    - ValidUser: the second account sends `<@ID>` with the id of somebody who is in no server of yours: `@unknown-user` becomes a name after a moment. Leave the channel, close the app, open both again: the page shows at once, the name follows.
    - ValidReply: open a channel where somebody answers a message much older than the page: "Message could not be loaded" becomes the message.
    - NewGuildSettings: switch it on, open Discord again, join a test server with a second client of the same account, then one in the emulator: both are muted after a moment. Leave and join again: not a second time.
    - Before a request is answered: switch the network off (`adb shell cmd connectivity airplane-mode enable`), open a channel with such a mention, press Home, wait a minute, come back, switch it on. Discord never stands still, and the name comes within a few seconds.
    - Open the share window (share a picture from the gallery to Discord) and close it while ValidUser works: no crash, no message that hangs.
    - Two accounts in the account switcher: a mention in a server only one of them is in gets its name.
12. **Held requests and pages.** The log says `requests held for a plugin` or `pages held for a plugin`; `held too long, gone on unchanged` must stay away.
    - BetterSearch: search `slop:3 hello` in a channel of a server, then in a private chat. The log has a line `a message search: …` that ends in `changed by a plugin` (by tabs) or `held for a plugin` (plain). `goes as it is` means that the app writes a search in another way: **send me that line**, it has all I need. Two messages, `one two three` and `one three`: `slop:0 one three` should find the second only, `one three` both.
    - `hello` alone: `goes as it is`.
    - Preloaded messages: BlockKeywords on with the word `banana`. The second account writes `a banana` in a private chat while Discord is closed in the emulator. Open Discord, do not open the chat: the log has the lines `preloaded messages…`, and neither the list of private chats nor the chat itself shows the text.
    - FriendInvites: `/phoecord view-friend-invites`, then `create-friend-invite`, then `revoke-friend-invites`: each answers after a moment, only for you, and no "thinking" row stays.
    - CustomCommands: `/phoecord tags action:create name:hi message:hello {{who}}`, then `/phoecord tag name:hi args:who=you`: the second device gets `hello you`, once.
    - SpotifyShareCommands: play a track on another device that shares its status, skip to the next one, `/phoecord track`: the link is sent.
    - BlockKeywords: `/phoecord blockword action:add word:banana`. The second device sends it: nothing shows. In a channel with more than 100 messages and a few of those, scroll up to the beginning: no gap at which loading stops. The same with NoBlockedMessages, "filter history" on, and a blocked account.
    - While such a page loads (leave the channel and come back) the second device sends a message and deletes another: the new one is there, the deleted one is not.
    - Airplane mode, then `/phoecord view-friend-invites`: after 10 s at most it says that it did not work. Off again: the next one works.
13. **Pictures and other sites.** FixImagesQuality with its option: an attached photo opens and shows in chat, a GIF moves. Dearrow: a YouTube link from the second device gets another title after a moment, and so do the ones on a loaded page. FixEmbeds with the option for received messages: a link to a post on X without a preview gets one.
14. **Notices.** `adb shell dumpsys notification --noredact | grep -A3 phoecord` shows them as well. The log says `notices given to Android: 1 so far`; `a notice was not shown: …` names what failed.
    - KeywordNotify: switch it on, `/phoecord keyword action:add word:banana`: the answer says that no server is watched. In a test server `/phoecord keyword action:watch`: "Servers watched: 1". The second device writes `a banana 🍌` there: a notification drops down over Discord with a round or plain speech bubble as its icon, the text whole with its emoji. With Discord in the background (Home) once more: a tap opens Discord and the notification goes. `/phoecord keywords` lists both.
    - On the plugin's page "Servers to watch" → "All servers": a match in another server comes too.
    - Six matches within a minute: five notifications.
    - RelationshipNotifier: switch it on, open Discord again, let the second account unfriend this one: "Friend removed" with its name. Remove this account from a test server: the notice names the server or its number. Leave another server yourself: no notice.
    - Android's settings, Discord, Notifications: "PhoeCord" stands there. Switch it off: no notice, Discord's own still come. On again, then all of Discord's off (or `adb shell pm revoke com.discord android.permission.POST_NOTIFICATIONS`, which ends the app: start it again): no crash, one line `notifications are switched off for Discord`.
15. **SilentTyping, SilentMessageToggle.** Look at the second device.
    - SilentTyping on, type for 15 seconds in a DM without sending: no "is typing" there, no error here, and the log counts `answered /channels/:id/typing` (`1`, `2`, `4` … `so far`). **How many in 15 seconds?** Two or three is what Discord sends anyway; many more would mean that it repeats the request. Then send the text: it arrives. Switched off: "is typing" shows.
    - The same in a channel with slow mode: the countdown after a message is there as before.
    - SilentMessageToggle on, `/phoecord silent`, a message to the second account in a DM: no sound or push there, a crossed-out bell beside the message. The next message pings. Once more with a picture attached.
    - "Always send silently" on its page: every message has the bell. An edited message stays what it was.
16. **All 41 on together.** Ten minutes of normal use: scrolling a busy server, sending, a call, the app in the background and back. No crash, no message that hangs grey, no visible slowdown. Then `adb shell am crash com.discord` twice right after a start: at the third start all are off, and `/phoecord toggle` brings one back.
