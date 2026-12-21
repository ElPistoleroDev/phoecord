# PhoeCord architecture

How PhoeCord is built, why it is built this way, and what breaks when Discord ships an update.

Checked against code: e7648d45, 2026-12-16 (after #921: the macOS rows, the element ID recorder and rules, the deleted-row cover; every file path named in the section on hooks was checked to exist); before: 6b26c3fd, 2026-12-13 (1.0.3): the automatic-update paragraph, Linux and CharacterCounter, the menu entry's `icon` and `when`; the rest was last read earlier.

---

## The core problem

Vencord patches the JavaScript of Discord's web client: the code arrives as text, so it can be found with a regex and rewritten. Project Phoenix is a native Rust + GPUI binary. It has:

- no JavaScript and no source to patch;
- **no stable ABI**: struct layout, symbol names, inlining and function order change from build to build, and symbols are stripped;
- frequent updates, so anything tied to addresses lives until the next patch.

The UI and theme layers target **Phoenix only**; on today's Electron client PhoeCord uses the network layer alone.

So PhoeCord splits the work into two layers by one rule: **everything that can be done with data is done on the network; we go into the client process only for what is visible on screen.**

| Layer | What it touches | Depends on | Breaks on a Discord update |
|:---|:---|:---|:---|
| **Network** | REST API, Gateway (websocket) | Discord's protocol: public, stable, versioned (`/api/v9`, `v=10`) | Almost never |
| **Theme** | GPUI palette, fonts, spacing | The client's theme structure | Rarely |
| **UI** | The client's own code: settings tab, message rendering | One specific binary build | On every large update; fixed by updating signatures |

---

## Crates

```text
                         phoecord-cli ───────────────┐
                        /     |      \               │
          phoecord-proxy  phoecord-plugin-runtime  phoecord-installer
                 │          │          │                 │
                 │   phoecord-plugins  │ (wasmtime)      │
                  \         │         /                  │
                   └── phoecord-core ┘ ◄─────────────────┘

   phoecord-loader (cdylib, inside the client) ── IPC ──► phoecord-proxy
   phoecord-plugin-sdk (+ phoecord-plugin-sdk-macros; wasm32, used by plugin authors) — no host dependencies
```

| Crate | Responsibility | Must not |
|:---|:---|:---|
| `phoecord-core` | `Val`, ETF, routes, Plugin API | Do I/O or async, depend on our other crates |
| `phoecord-proxy` | TCP/TLS, `CONNECT`, MITM, REST, Gateway, codecs, CA, trust | Know about specific plugins |
| `phoecord-plugin-runtime` | Plugin chain, manifest loading, WASM host, limits | Do network I/O |
| `phoecord-plugin-sdk` | WIT bindings, the guest `Plugin` trait and the `#[phoecord::plugin]` macro (from `phoecord-plugin-sdk-macros`); example `examples/hello-plugin` | Depend on `phoecord-core` or host crates |
| `phoecord-plugins` | Built-in native plugins | Bypass `Host` |
| `phoecord-loader` | Proxy DLL, AOB, hooks, theme engine, IPC with the proxy | Be required by network plugins |
| `phoecord-installer` | Client discovery, CA, DLL install/remove, Vencord import | Act without an explicit user action |
| `phoecord-cli` | `phoecord …` commands | Hold logic that is not in a library |

---

## Network layer

The base is the v0 proxy, which already works with today's Discord; its migration is in the [Phase 1 plan](phase-1/README.md).

1. The client sends `CONNECT host:443` to `127.0.0.1:18463`. Non-loopback connections are refused.
2. A host on the `intercept` list (`discord.com`, `*.discord.com`, `discordapp.com`, `gateway*.discord.gg`) → TLS is terminated with a certificate from the local CA, and a separate TLS connection to Discord is opened and verified against `webpki-roots`. Everything else is `copy_bidirectional` without decryption.
3. **REST**: the path is normalized (`/api/v9/x` → `/x`). The JSON body is decoded only if `Chain::wants(EventKind::RestRequest{..})`. `Verdict::Reply` answers locally (that is how `NoTrack` works).
4. **Gateway**: encoding and compression come from the query (`encoding=json|etf`, `compress=zlib-stream|zstd-stream`). Every frame → `Val` → chain → back. Once any frame has been changed, everything after it is compressed with PhoeCord's own context, so the client always sees a valid stream.
5. If no active plugin wants the Gateway, frames pass through without decoding.

| Plugin | Events |
|:---|:---|
| `NoTrack` | `RestRequest` `POST /science`, `/metrics`, `/error-reporting-proxy` → `Reply 204` |
| `SilentTyping` | `RestRequest` `POST /channels/{id}/typing` → `Reply 204` |
| `MessageLogger` | `Dispatch` `MESSAGE_DELETE` / `MESSAGE_UPDATE` + a `MESSAGE_CREATE` cache; the deletion is kept: drawn by the row hook where the loader subscribes, else the event is rewritten into an update |
| `FakeNitro` | `RestRequest` `POST …/messages` (emoji → links), `Dispatch` `READY` (Nitro flags) |
| `ClearURLs` | `RestRequest` `POST`/`PATCH …/messages`: strip tracking parameters |
| Slash commands | `RestRequest` `POST /interactions` for PhoeCord-prefixed commands → local `Reply`; the command list is merged into `GET …/application-commands` |

### Phoenix and the proxy

The Electron client honours `--proxy-server` and trusts the system store. Phoenix `0.1.0.2208` on Windows does too: **option 1 is chosen, no hook** (ruling, 2026-11-26; evidence in [`research/phoenix-recon.md`](research/phoenix-recon.md)). It ignores `HTTPS_PROXY`, so the proxy is passed with `--proxy-server` (the system proxy works as well). Seen from one account up to the gateway `READY`; no pin on `discord.com` and `gateway.discord.gg`. The other options stay here in case a later build changes:

1. Phoenix honours a proxy setting and the system store: no hook is needed, `phoecord launch` is enough.
2. It ignores the proxy but trusts the system: the loader sets the proxy at startup (a hook on HTTP client creation).
3. Pinning or its own root set (`webpki-roots` built into the binary): the loader adds the local CA to the process's root set. The name constraint still applies.

Error reporting (`o64374.ingest.sentry.io`) goes around the proxy.

### Two transports: proxy today, in-process on Phoenix

The plugin chain does not know where an event comes from, so the same `Chain`, native plugins and WASM sandbox run behind two transports:

| | Proxy (today) | In-process (target on Phoenix) |
|:---|:---|:---|
| Where | `phoecord run`: a local proxy on `127.0.0.1` with a per-install CA | Inside `Discord.exe`: the plugin runtime is linked into the loader, which `phoecord launch` injects at start (2.1.7), and hooks the client's own network read/write functions next to the UI hooks |
| Clients | Today's Electron client on Windows, macOS, Linux; Phoenix as a fallback | Phoenix on Windows; on Linux Phoenix runs proxy-only in 1.0.0 (the in-process transport there is task 3.4.6); on macOS (Apple Silicon) Phoenix runs through the proxy (P.93) and, since #884, with the loader in a re-signed copy (P.89: the settings page and the first plugins; the rest of the UI layer is still to port) |
| Needs | A trusted local CA, a port, a background process | No CA, no port, no extra process; VPNs and zapret see only `Discord.exe` |
| Survives client updates | Yes: only Discord's wire protocol matters | No: network hooks need fresh signatures after an update, like UI hooks |
| Install | CA trust + autostart | A "Discord Phoenix (PhoeCord)" shortcut that runs `phoecord launch --channel phoenix`; nothing is copied into the client's folder (2.2.8). The CA is trusted anyway, for the fallback. Windows autostart: a `PhoeCord` entry runs the proxy (`run`); the setup's "Open Discord with PhoeCord at sign-in" option (default on, `phoecord autostart discord on\|off`, `setup --no-discord-autostart`) adds an entry that starts Discord through PhoeCord and takes Discord's own entries away, `uninstall` puts them back. The shortcuts carry the client's icon and PhoeCord's AppUserModel ID (`PhoeCord.DiscordPhoenix`), so the taskbar shows Discord's icon |

**The boundary between them** is `Engine` in `crates/phoecord-transport` (task 1.1.12). It owns the `Chain`, the host state (account facts, KV store, rate limits, timers, strings) and the live config, and knows nothing about sockets, TLS or HTTP. A transport calls its entry points and acts on what they return:

| Entry point | Event | Gives back |
|:---|:---|:---|
| `Engine::on_request(method, route, body)` | REST request | `RequestOutcome` (forward, forward with a rewritten body, or a local reply) and `Effects` |
| `Engine::on_response(method, route, status, body)` | REST response | whether the body was rewritten, and `Effects` |
| `Engine::on_dispatch(payload)` | Gateway, server → client | `DispatchResult`: the payload, extra payloads, changed/drop, sends the plugins queued |
| `Engine::on_send(payload)` | Gateway, client → server | `SendResult`: changed/drop, queued sends, local payloads |

Around them: `Engine::chain_queued` runs queued sends through the Send chain once, `Engine::fire_timer` runs a due timer (the transport owns the clock: `Timers::next_due` / `take_due`), and `Engine::apply` / `sync_packages` follow config and `plugins/`. `Effects` is what plugins queued outside a gateway frame: `locals` go to the client, `frames` (already through the Send chain) go to the server.

What each transport supplies:

| | Proxy (`phoecord-proxy`) | In-process (loader, Windows; first run live on Phoenix 0.1.0.2208, 2026-11-27) |
|:---|:---|:---|
| Event source | `rest.rs` and `gateway.rs` decode HTTP and WebSocket frames from the intercepted TLS streams | Inline detours on the client's own functions: REST `send` and its response future's `poll` (`hooks/detour.rs`, 2.2.2), the gateway frame inflater (`hooks/gateway_recv.rs`, 2.2.3) and `send_text`, the one function every outgoing text frame ends in (`hooks/gateway_send_text.rs`, 2.2.4; the frame encoder detour `hooks/gateway_send.rs` is the fallback when that signature is missing) |
| `Network` (`Host::rest`, `Host::fetch`) | `hostnet::Net`: session headers copied from the client's own requests, Discord's rate-limit buckets, TLS, the `upstream` proxy | `phoecord_loader::net::LoaderNet` (2.2.7): the same rules (`phoecord_transport::net_rules`) over a small blocking HTTPS client (`ureq`, rustls) of its own; the session comes from the `send` detour, which reads a Discord API request's headers (`abi::read_headers`) only while there is no session or the last refresh is over 60 s old. An `upstream` proxy is refused in-process for now (the call fails with an error, it is never sent directly) |
| Timer clock | A tokio task (`timers::drive`) | One thread (`transport::Clock`) |
| Delivering `Effects` | `locals` to a broadcast the gateway tasks read, `frames` to the newest live gateway connection (`live.rs`) | `locals` queue until the dispatch detour takes them (dropped without that hook); `frames` would need a way to originate a send: the outgoing hook (2.2.4) only sees, rewrites and drops frames the client itself sends, so plugin frames are dropped and logged (`transport::Delivery`) |
| Not needed | | CA, port, TLS, extra process |

Why not in-process on today's client: Electron's network stack is Chromium's (BoringSSL) and the Gateway lives in the sandboxed renderer process, so hooks there are fragile and plugins could not read their config or data. Why not proxy-only on Phoenix: the loader is needed there anyway for the UI, so moving the network hooks into the same DLL removes the CA, the port and the extra process. Stage 2.1 showed what Phoenix's network stack is ([`research/phoenix-recon.md`](research/phoenix-recon.md), part 3): a `reqwest` transport with a hookable `send` and response `poll`, a gateway registry built per instance at run time (hooked through its build/insert path, not a static table) and an outgoing send path. So in-process becomes Phoenix's main transport (2.2.2–2.2.4 and 2.2.7 are done on Phoenix 0.1.0.2208; ruling of 2026-11-29, issue #232), and the proxy stays as the fallback when signatures for a new build are missing. Phoenix's error reports (Sentry) connect directly, so on the proxy transport NoTrack cannot block them.

**Choosing the transport for Phoenix (rulings, 2026-11-26; task 2.2.8).** The choice is made by `phoecord launch` before the client starts, because `--proxy-server` is a command-line flag: it checks `Discord.exe` with the same locators and `phoecord_loader::plan` as `phoecord check`, caching the result by the client's `.text` hash together with a hash of the signature folder, so a Phoenix update or a signature hot-fix (2.2.10) both re-run the check. It is all or nothing per launch: every entry point found → in-process and no proxy process at all (the loader reads `config.toml` itself, no pipe); any one missing → the whole launch goes through the proxy and the loader does the UI only, so traffic never passes the chain twice. One read-only exception (2.4.28): so the UI has data on a build where in-process cannot start (0.1.0.2498), the loader installs the gateway inflate hook without writing to it and hands each dispatch to a second engine of its own, `start::observer_engine_from`, that runs only `phoecord_plugins::OBSERVER_PLUGINS` (the plugins that just record UI state; MessageLogger is not one; ShowMeYourName runs in observer mode, recovering the real nicknames the proxy's copy wrote) on a `Shared::read_only` host with no network, toasts, disk writes or timers, and whose answer is thrown away; the proxy keeps the wire. A hook that fails during a session is not switched to the proxy live: network plugins stay off until the client restarts, and the build is marked failed so the next launch uses the proxy until a signature hot-fix. The CA is installed up front anyway, since the fallback can be needed at any launch. `--transport auto|proxy|in-process` (or `[phoenix] transport` in `config.toml`) overrides the choice. On macOS and Linux Phoenix always uses the proxy. In code: `phoecord_installer::phoenix::choose` decides from `phoecord_loader::check::transport_plan` (the hook locators of `phoecord_loader::found`, compiled without the `dll` feature too) and `Plan::all_in_process`, with the cache in `phoecord_loader::choice::CheckCache` (`phoenix-check.json`). `launch` passes the decision to the injected loader in its environment (`PHOECORD_TRANSPORT`, plus the cache path and the signature folder's hash for the "failed" mark). The gateway side is hooked on the frame inflater, not the event registry: the registry's handlers receive typed actions, while the inflater still holds each event as JSON (2.2.3). Both seams are in place (2.2.7): in an `in-process` launch the loader builds its own `Engine` from `config.toml` (built-in plugins and the WASM packages, linked into the DLL), starts the transport, its timer clock and the `send` detour (`phoecord_loader::start`); when an entry point is missing in memory or the detour does not install, it hooks nothing and calls `choice::mark_failed`, so the next launch of that build uses the proxy. With all four hooks found (2.2.2–2.2.4), `auto` chooses in-process on Phoenix 0.1.0.2208 (checked live, 2026-11-27). Plugins' `Host::rest`, `rest_files`, `fetch` and `fetch_with` work in-process (2.2.7): `engine_from` gives the engine a `LoaderNet`, and the transport tells the `send` detour when to hand it the client's request headers (`InProcessTransport::wants_session` / `session`); the session, rate limits, route and URL checks and size limits are the proxy's own rules from `phoecord_transport::net_rules`, so both transports behave alike, except that an `upstream` proxy is not supported in-process yet. Not yet in-process: local replies (ruled 2026-11-27: `send` returns a ready response future of the client's type, needs RE), delivering what plugins queue for the client, and the full `READY` the proxy forces (`full_ready`).

For VPN and zapret users on the proxy transport, the proxy can send its upstream connections through an upstream proxy (SOCKS5 or HTTP), so Discord traffic takes the same tunnel it would without PhoeCord (task 1.1.11).

---

## Plugin API v1

Developer documentation for third-party plugin authors (quick start, every event, every right, publishing, localization) is in [`docs/plugins/`](plugins/README.md); this section is the design.

The v0 proxy gave each plugin a trait with eight hooks and direct access to `Config` and `Account`. That cannot cross a sandbox boundary. PhoeCord reduces the contract to three types (`crates/phoecord-core/src/plugin.rs`):

```rust
pub trait Plugin: Send + Sync {
    fn manifest(&self) -> &Manifest;
    fn wants(&self, event: &EventKind) -> bool;          // cheap filter: do not decode what nobody needs
    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict;
}

pub enum Event<'a>   { RestRequest{..}, RestResponse{..}, Dispatch{..}, Send{..}, Ui(UiEvent) }
pub enum UiEvent<'a> { MenuAction { entry, channel_id, message_id } }
pub enum Verdict     { Pass, Changed, Drop, Reply { status, body } }
pub trait Host       { setting, kv_get, kv_set, self_id, notify, log, emit_send, emit_dispatch,
                       plugin_enabled, set_plugin_enabled, set_setting, append_data, guild_emojis, channel_guild, rest, fetch,
                       t, schedule, cancel_schedule, fetch_with, request_query }
pub trait ChainHost: Host { begin_plugin, set_fetch_hosts }   // host side, only the chain calls it
```

`Event`, `EventKind`, `UiEvent`, `Verdict` and `Layer` are `#[non_exhaustive]`; `Manifest`, `MenuEntry`, `SettingSpec` and `HostResponse` too, built with `Manifest::new(id, name, version, description)`, `MenuEntry::new(id, label)` and `HostResponse::new(status)` and then filled through their public fields. A host treats a verdict it does not know as `Pass`. Fallible `Host` methods return `Result<_, String>`; the text is for logs and people, not a contract to match on.

UI events come from the Phoenix loader's UI hooks (Phase 2.3). `UiEvent::MenuAction` is a click on one of the plugin's `Manifest.menu` entries (`MenuEntry { id, label, menu, icon, when }`, `label` a key of the plugin's `.ftl`, `icon` the name of one of the client's `icons/<Name>.svg` or none (issue #497, additive; since 1.0.3 it also draws a `chat_bar` or `server_list` button as that icon, the label becoming its tooltip), `when` a `MenuWhen` (`always`, `own_message`, `has_attachments`, `has_images`, `has_videos`, `has_text_files`, `has_custom_emoji`, `has_media`; additive, 2026-12-13) that says on which messages the entry is drawn, decided from the flags the transport keeps of every message it sees (`phoecord_core::message_facts`; on the proxy transport the proxy pushes them to the loader); `[[menu]]` in a package's `plugin.toml`) in a message's context menu; `UserMenuAction`, `ChannelMenuAction` and `ServerMenuAction` are the same for entries whose `menu` is `MenuKind::User`, `Channel` or `Server` (2.3.11, additive). `TitleBarAction` (`MenuKind::TitleBar`, #541, additive) is a click on a plugin's button in the window's title bar, with the channel shown when the loader knows it. A menu click goes to the declaring plugin only (`Chain::ui_to`). Every UI event has a stable `snake_case` name (`UiEvent::name`) and a `Val` form (`to_val` / `from_val`, ids as strings): that is what the loader's `ui.event` IPC message and WASM plugins carry, and what `plugin.toml` filters on (`events = ["ui:menu_action"]`). The client's optimistic delete (2.3.6) is not a UI event but a dispatch named `LOCAL_DELETE_EVENT` (`PHOECORD_LOCAL_DELETE`, `d` shaped like `MESSAGE_DELETE`), like `TIMER_EVENT`. `Engine::on_request` sends it when the client's `DELETE /channels/{c}/messages/{m}` goes out (unless a plugin answered or dropped it), so it works on both transports with no UI hook; `Engine::wants_request` says yes to that route when a plugin wants the dispatch, so the in-process `send` detour does not skip it. The native store function was not needed (ruling 2026-11-27).

`Host::rest(method, route, body)` calls Discord's API as the user's own client session: the proxy keeps the client's `Authorization` and client headers in memory only (never on disk, in logs or in a plugin's hands; dropped after 30 minutes without client traffic or on a 401), sends only to the client's own API host with a plain route, and applies 5 calls per 5 s per plugin (bursts allowed, 1/s on average), 5/s overall and Discord's own rate-limit buckets; a refusal says `retry in X s`. `Host::schedule(after_ms, tag)` asks for a `PHOECORD_TIMER` dispatch (`d.tag`) for the calling plugin only (`crates/phoecord-proxy/src/timers.rs`: 50 ms minimum, 24 h maximum, 64 pending per plugin, memory only); `cancel_schedule(tag)` drops them. Sends queued outside a gateway frame (REST events, timers) go to the newest live gateway connection at once (`live.rs`), and every plugin-queued send passes the Send chain once (sends queued while chaining are not chained again). A plugin that sends from a timer should want gateway events, otherwise the connection may be a raw passthrough and the send is dropped with a log line. `Host::fetch` calls an outside HTTPS host only if the plugin lists it (`fetch = [...]` in `plugin.toml`, `Manifest.fetch` for built-ins; an entry `*.example.com` matches exactly one more label), plus exact host names the user adds for that one plugin in `config.toml` (`[plugins.<id>] fetch_hosts = [...]`, task 2.4.2 c; a plugin cannot write `config.toml`, so it cannot widen its own list); `Host::fetch_with` adds the plugin's own headers, refusing `Host`, `Authorization`, `Cookie`, `Proxy-*` and hop-by-hop names and any CR/LF; no Discord credentials, no cookies, no redirects, a 16 MB answer cap. `HostResponse` carries status, selected headers, JSON body or text, and the raw `bytes` when the answer is not JSON (images, GIF frames). `Host::rest_files(method, route, payload, files)` sends files to Discord's API as `multipart/form-data` (`payload_json` + `files[n]`, at most 10 files and 25 MB), with the same session, route rules and rate limits as `rest`. Both go through `upstream` when it is set.

`RestResponse.body` is mutable: a plugin that returns `Changed` makes the proxy send the rewritten JSON. `emit_dispatch` queues a server → client frame only this client sees (used for local slash command answers); from a REST event the proxy broadcasts it to open gateway connections. `append_data` is the only way a plugin writes a file: one line into `data/plugins/<id>/<file>`.

Translate uses the existing local dispatch to apply and restore displayed message content. These partial updates do not pass through the inbound plugin chain. The transport tells Translate about server deletions before the normal chain, so its translation state is cleared even when MessageLogger retains the row.

Chain rules (`phoecord-plugin-runtime::Chain`): plugins run in load order; the first `Drop` or `Reply` stops the chain; `Changed` from any plugin means re-encoding.

Versioning: `API_VERSION` in the manifest; **v1 is frozen** (2.4.3). Minor (old plugins keep working, `API_VERSION` stays 1): a new `Host` method with a default, a new variant of the `#[non_exhaustive]` enums, a new field of `Manifest`, `MenuEntry` or `HostResponse`, a new dispatch name. Changing or removing anything is major; the host keeps an adapter for the previous major version for one cycle.

The WIT boundary (`wit/phoecord.wit`) is stricter, because wasmtime type-checks a component's imports and exports when it loads: a WIT `variant`, `enum` or `record` with one case or field more or less than the host's makes every plugin built against the old one fail to load (seen in 2.4.3: a guest built before the `ui` case was refused with `expected variant of 5 cases, found 4 cases`). So at the WIT boundary only these are minor: a new function in `interface host`, a new UI event *name* under the generic `ui(ui-event { name, payload })` case, a new dispatch name. `wit/frozen/phoecord-1.0.0.wit` is the frozen copy; `crates/phoecord-plugin-runtime/tests/frozen_wit.rs` fails when `interface types` or the world drift from it or a host function changes, and loads a guest built against it (`tests/compat-guest/`). A WASM package built for PhoeCord 0.5 or earlier (before the `ui` case) must be rebuilt with the v1 SDK; the runtime says so when it refuses one.

### The `plugin.toml` manifest

```toml
id = "clear_urls_wasm"
name = "ClearURLs (WASM example)"
version = "0.1.0"
description = "Strips tracking parameters from links you send"
authors = ["someone"]
vencord = "ClearURLs"
layers = ["network"]
api = 1
events = ["rest_request:POST /channels/*/messages"]   # what the host lets into the plugin: kind or kind:glob
rights = []                                            # kv, notify, emit_send, emit_dispatch, guilds, fetch, rest, plugins, data
fetch = []                                             # outside hosts for the `fetch` right

[[menu]]                                               # optional: message context menu entries (Phoenix)
id = "copy_clean_link"                                 # comes back as `ui:menu_action`'s `entry`
label = "menu-copy-clean-link"                         # a key of the plugin's i18n/<lang>.ftl
icon = "Link"                                          # optional: the client's icons/<Name>.svg beside it

[[setting]]                                            # optional: what the settings tab shows
key = "keep_utm"                                       # the config key Host::setting reads
kind = "bool"                                          # bool, number, text, choice (+ options) or list
default = false                                        # must fit the kind
label = "setting-keep-utm"                             # a key of the plugin's i18n/<lang>.ftl
```

Unknown fields are refused. There is no `[settings]` and no `[i18n]` table: a user's settings are `[plugins.<id>]` in `config.toml`, and a package's strings are `i18n/<lang>.ftl` files. A REST filter matches `"METHOD route"` with a space (`rest_request:POST /channels/*/messages`). A plugin with menu entries lists `"ui:menu_action"` in `events` to receive the clicks. The full field list, the event filters, the rights and the packaging are in [`docs/plugins/`](plugins/README.md) (developer docs for third-party plugin authors).

---

### Archived plugins

A built-in plugin that cannot work on the current client is archived, not deleted (ruling 2026-12-09): its id and reason go into `phoecord_core::archived::ARCHIVED`. It is then absent from the settings, `phoecord plugins` and the site, has no commands or hooks, and `enabled = true` for it is ignored with one log line. Its code stays and is still tested; the list is in [`PLUGINS.md`](PLUGINS.md#archived).

### Licensing of plugins

PhoeCord is GPL-3.0-or-later. The plugin SDK (`phoecord-plugin-sdk` and `phoecord-plugin-sdk-macros`), the WIT contract (`wit/`) and the plugin templates are MIT, so a third-party WASM plugin, which only talks to PhoeCord through that contract, may use any license. A plugin that adapts Vencord code is GPL-3.0 itself.

## Dynamic plugins: choosing a runtime

| | WASM (wasmtime, Component Model) | Lua (mlua) | QuickJS (rquickjs) |
|:---|:---|:---|:---|
| Sandbox | Strong: isolated memory, only explicit imports | Weak: the stdlib must be scrubbed | Medium |
| Author languages | Rust, Go, C, AssemblyScript, JS (via componentize-js) | Lua | JS/TS, familiar to Vencord authors |
| Speed on the hot path (every Gateway frame) | Close to native | Good | Worse, GC pauses |
| Limits | Fuel and epoch interruption, memory limits built in | Instruction hooks | Memory limit and interrupt handler |
| Typed contract | WIT → generated bindings for host and guest | None | None (only `.d.ts`) |
| Size | wasmtime ≈ 10–15 MB | ≈ 0.5 MB | ≈ 1 MB |

**Decision (23.11.2026, see `docs/DECISIONS.md`):** the main runtime is **WASM (wasmtime + WIT)**. The contract is written once in `wit/phoecord.wit` and mirrors `phoecord-core::plugin`. JS authors write TypeScript and build a component with `componentize-js`, so a separate QuickJS is not needed. Lua is rejected: too weak a sandbox for code that sees every message.

How it is built (`crates/phoecord-plugin-runtime/src/wasm.rs`, `package.rs`): WIT has no recursive types, so a `Val` crosses the boundary as a `tree`, an index arena whose `nodes[0]` is the root; the host checks bounds, depth and single use of every node a guest returns. Each plugin has its own `Store` on a worker thread, and `host` imports are served over channels, so no `unsafe` is needed. A package is `plugins/<id>/plugin.toml` + `plugin.wasm`; `events` globs become `wants`, and `rights` (`kv`, `notify`, `emit_send`, `emit_dispatch`, `guilds`, `fetch`, `rest`, `plugins` for reading and switching other plugins, `data` for `append_data`; none by default) gate `Host` methods: a denied call returns an error to the guest. The chain has a built-in segment and a dynamic segment synced from the data folder's `plugins/` the moment a file-system notification arrives (`watch.rs`, 50 ms debounce; a 2 s scan replaces the notifications if they fail, a 30 s scan backs them up): a new package loads, a removed one unloads, a changed one is swapped in at once, and a broken new version leaves the old one running. A built-in id wins over a package with the same id.

Guest limits: no WASI files or sockets (WASI imports trap); a per-event time limit (wall time minus host calls): over the 50 ms soft limit the event still completes but counts as a strike, and 3 strikes in 60 s disable the plugin; at the 1 s hard ceiling epoch interruption stops the guest and disables it at once. Measured overhead of the WASM path: about 26 µs per event per plugin on a MESSAGE_CREATE payload (Windows, release, `cargo bench -p phoecord-plugin-runtime`); a memory limit (32 MB by default); on a panic or a limit hit the plugin is disabled until restart and the event passes as `Pass`.

Built-in plugins stay native for now (`phoecord-plugins`); once the WASM runtime is stable they move to WASM packages, except those where every percent of CPU matters.

---

## UI layer: the loader

### Getting into the process (Windows)

**DLL sideloading.** Windows looks for DLLs in the application folder first. `phoecord-loader` is built as `version.dll` (or `winhttp.dll`, chosen from Phoenix's import table) and placed next to the client exe.

1. `DllMain(DLL_PROCESS_ATTACH)`: nothing heavy (loader lock). Load the real `version.dll` from `System32` by full path and start a worker thread.
2. All exports (`GetFileVersionInfoW` and so on) forward to the system DLL.
3. Worker thread: check the client version → load the signature set → install hooks → report to `phoecord-proxy` over IPC (see "Loader ↔ proxy IPC").
4. Discord's updater puts a new version into a new `app-x.y.z` folder → `ensure_loader` copies the DLL there on the next `phoecord launch` or autostart (see "Installer and releases", loader step).

macOS (Apple Silicon) is reached with `DYLD_INSERT_LIBRARIES` into a re-signed copy of Phoenix (below, P.89); Linux Phoenix is reached with `LD_PRELOAD` (below).

**Phoenix is different (2.1.7): launcher injection, not sideload.** `phoecord dev inject` (`crates/phoecord-loader/src/inject.rs`): `CreateProcess` suspended, `QueueUserAPC` to call `LoadLibraryW` on PhoeCord's DLL on the target's own main thread, then `ResumeThread`. Confirmed live on a real Phoenix process with PhoeCord's own loader (not a third party): `version.dll` stays the real one from `system32`; the payload is mapped by an ordinary `LoadLibraryW`, `DllMain` and the worker ran, detected the build and degraded cleanly (no signature table for it yet), no crash. A third-party tool already on the owner's machine had shown the same method working, in 858 ms, before this. `phoecord launch --channel phoenix` uses the same injection on every launch (2.2.8), in both transport modes, with the loader DLL found next to `phoecord` (`version.dll`, `loader::default_source`); without it, Phoenix starts plainly through the proxy. The above sideload steps remain how today's Electron client is reached.

**Early-access Phoenix inside ordinary Stable Discord (2026-12-11): launcher injection, not sideload.** Discord's early access (User Settings → Phoenix → Switch to Phoenix) installs Phoenix as `%LOCALAPPDATA%\Discord\phoenix-<version>\Discord.exe` beside the Electron `app-<version>` folders (data in `Discord\phoenix`), and Discord's own launcher starts it when `launcher_settings.toml` says `distribution = "phoenix"`. A `version.dll` beside that exe is never loaded (live check, 2026-12-11: Phoenix resolved `C:\Windows\SYSTEM32\version.dll`; an earlier 0.10.x build tried it), so PhoeCord gets in only through `phoecord launch --channel phoenix`, which starts the newest `phoenix-*\Discord.exe` in place with its own data (never downloading or placing anything in Discord's folder) and always injects the loader (`phoenix::dlls_to_inject`). Users open it with the "Discord Phoenix (PhoeCord)" shortcut (`early_access::ensure_shortcuts`: made by `setup`, `run` and `launch`; a second one, "Discord Phoenix (PhoeCord, other install)", only when PhoeCord's own install exists too). A Stable launch through PhoeCord whose `launcher_settings.toml` says `distribution = "phoenix"` starts the early-access Phoenix. After Discord updates Phoenix the shortcut just starts the newer folder; a build that does not pass `phoecord check` starts gate-only. `uninstall` still removes a `version.dll` and `phoecord-loader.txt` the 0.10.x build placed in the `phoenix-*` folders. PhoeCord's own Phoenix install (`DiscordPhoenix\app`) keeps its way (`launch --client <DIR>`).

### Getting into the process (Linux, 3.4.3)

`phoecord launch --channel phoenix` starts Phoenix (`bin/discord-phoenix`, or Discord's `Discord` script that runs it) with `LD_PRELOAD=libphoecord_loader.so` (beside `phoecord`, in its `loader` folder or in `/usr/lib/phoecord-installer`, `loader::default_source`) and the same `PHOECORD_*` variables as on Windows (`crates/phoecord-cli/src/linux_launch.rs`). The proxy transport is the default: `--proxy-server`, `HTTPS_PROXY` and `ALL_PROXY`; in-process needs the network detours' System V entries (follow-up 3.4.6), so `auto` does not choose it: Linux Phoenix is proxy-only in 1.0.0. Linux Phoenix has no access screen, so there is no gate-only start and no access-gate hook; the build is read from its `phoenix-x.y.z` folder. Before the start, the structural locators run on the ELF file when its build has no cached result (`linux::locate`, `locators.json` in the data folder), as `warm_structural` does on Windows.

1. **Constructor** (`linux/entry.rs`, an `.init_array` entry): runs before the client's `main`, single-threaded, like `DllMain` in an injected Phoenix. `LD_PRELOAD` is inherited by every program the client starts, so it acts only in an executable named exactly `discord-phoenix` without `--type=` (not Phoenix's own crash handler) (`linux/start.rs`) and returns at once anywhere else. It places the early hooks (`linux/early.rs`) and starts the worker thread; it does not log.
2. **Worker**: reads its own image (`/proc/self/exe`, `/proc/self/maps`, the program headers through `process_vm_readv`), identifies the build (its `phoenix-x.y.z` folder and the SHA-256 of its code segment in the file), takes the structural targets from the cache or runs them, logs them and the network plan to `loader.log` in PhoeCord's data folder, and reports `hello` / `status` to the proxy over the socket.
3. **Hooks**: the engine is `hook.rs` on both systems. On Linux the detour is PhoeCord's own (`linux/detour.rs`; `retour` does not build for x86-64 Linux): the prologue is relocated by iced's block encoder into a page mapped within ±2 GB, the target gets a 5-byte `jmp`; the other threads are held by a real-time signal whose handler parks each one and records its `rip` (`linux/suspend.rs`). Nothing in that window allocates.
4. **3.4.4 (1.0.0)**: every detour of the Windows loader reads Win64 registers and the Windows build's layouts, so on Linux a located target is hooked only through a System V entry written for it (`early::sysv_entry` for the early hooks; the worker's steps shared with Windows in `worker.rs` for the rest). Hooked on Linux: the gateway observer, the overlay and toasts, the theme, PhoeCord's settings section and pages, the context menus (message, user, channel, the server's "PhoeCord" submenu), profile sections, plugin windows, the 2.4.23 client patches, avatar and banner clicks, the plugins' surfaces in the chat, lists and window, the account panel and toolbox. **Not on Linux**: the network detours (the in-process transport, 3.4.6), CharacterCounter's draft reader (it reads the draft from the client's mapped image, Windows only), streamer mode's automatic switch and the owner crown. A target that cannot be hooked leaves the client untouched, which is also what any failure leads to.

### Phoenix on macOS (P.93: proxy; P.89: the loader)

`phoecord launch --channel phoenix` starts Discord's own early-access Phoenix (`~/Library/Application Support/discord/phoenix-<version>/Discord.app`, found by P.92) through LaunchServices; P.93 started that bundle in place, since P.89 (#884) it starts PhoeCord's re-signed copy of it (`phoecord_installer::mac_copy`, `<data>/phoenix-macos/Discord.app`, ad hoc, no hardened runtime), the same way: `open -W -n -a <bundle> --env HTTPS_PROXY=… --env HTTP_PROXY=… --env ALL_PROXY=… --env NO_PROXY=… --args --proxy-server=…` (`launch::client_command`). The client is then its own responsible process for TCC, which keeps Discord's folder and `libdiscord` its own; `-W` makes `open` return only when that Phoenix quits, so the launch's proxy stops with it, as on Windows and Linux. Discord's own bundle keeps the hardened runtime, which ignores `DYLD_INSERT_LIBRARIES`, so the loader (`libphoecord_loader.dylib`, `crates/phoecord-loader/src/macos/`, found in PhoeCord.app's `Contents/Frameworks`) goes only into the copy, and its loader and proxy variables are also baked into the copy's `LSEnvironment`, so Phoenix's own restart (Cmd+R) keeps PhoeCord. The plugins that work on traffic run, and on Apple Silicon so does the UI layer for the plugins whose locators are found on arm64 (PhoeCord's settings page and the plugins listed under P.89 in `docs/PLUGINS.md`); the others stay off. Without the loader (P.93 alone) an account Discord does not let into Phoenix got Discord's own "No Access" screen (checked on Stable 2.0.101321, 2026-12-13); the loader patches the access gate and `client_access::enforced` as on Windows (`[phoenix] access_gate = false` leaves them). Its TLS trusts the system's store, so the start stops before Discord runs when macOS does not trust PhoeCord's CA: `trust::is_trusted` asks `security verify-cert`, because `add-trusted-cert` can leave the certificate in the keychain with no trust setting.

### Loader ↔ proxy IPC

A Windows named pipe per user, `\\.\pipe\phoecord-<user SID>`; on Linux a Unix socket per user, `$XDG_RUNTIME_DIR/phoecord/loader.sock` (or `/tmp/phoecord-<uid>/loader.sock`): its folder `0700` and owned by the user or the proxy refuses to bind, the socket `0600`, every peer's uid checked (`SO_PEERCRED`), the same API (`pipe_unix.rs`). The proxy (`phoecord run` / `launch`) is the server; the loader, in the main client process only, is the client. On macOS the socket is served too, and the loader connects to it since P.89.

- **Who may connect.** The pipe's security descriptor is `D:P(A;;GA;;;<your SID>)`: a protected ACL with one entry, generic-all for the user running the proxy. No `Everyone`, no `SYSTEM`, no `Administrators`; remote clients are refused (`PIPE_REJECT_REMOTE_CLIENTS`); the proxy creates it with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a second `phoecord run` gets an error instead of sharing the name. The client opens it with an anonymous impersonation level.
- **Protocol.** JSON lines (UTF-8, newline-terminated), one message per line, each with `v` (protocol version, now 1) and `type`: `hello` (loader version, client build, `.text` hash, pid, detection time), `status` (UI layer on/off and why), `settings.get` / `settings.set` (answered by the proxy with `settings.value`, from the `[loader]` table of `config.toml`; keys are 1-64 characters of letters, digits, `_`, `-`; values are booleans, numbers or strings) `ui.event` (name + JSON payload; `menu_action` runs a plugin's context-menu entry through the proxy's chain, others are logged) and `menu.get` / `menu.items` (the entries of the running plugins for the loader's context-menu hook, each with its menu kind; 2.3.5, 2.3.11). `phoenix.store` (loader → proxy, once, no answer: Phoenix's data folder, whose `store/<account>/cache.sqlite` MessageLogger reads read-only, `Host::phoenix_message`) and `logger.sub` / `logger.push` (a connection the loader keeps open while its message rows know which message they draw: the proxy pushes MessageLogger's marks, all of them first and then what changed, and meanwhile its MessageLogger drops the deletions it keeps and leaves the text alone; 2026-12-13). A line over 64 KiB, invalid JSON, an unknown `type` or another `v` drops the connection.
- **WhoReacted.** On proxy launches the loader's worker sends `reactions.get` with a drawn message id, never a channel, emoji or route. `reactions.value` returns just the groups to draw (emoji, count and up to five user ids and avatar hashes each) and whether more are pending. Only the enabled plugin's existing timer fetches reactors, for reactions it already knows from client traffic. An older proxy closes this separate connection; the client's own reactions still work.
- **Where it is defined.** `crates/phoecord-loader/src/ipc.rs` holds the message types and the line codec, with no OS code; the proxy depends on `phoecord-loader` with the `dll` feature off and uses the same types, so there is one definition and the loader never depends on the proxy. The pipe itself and all its `unsafe` are in `crates/phoecord-loader/src/pipe.rs`; the proxy serves it through that safe API (`crates/phoecord-proxy/src/ipc.rs`), which keeps the rule that `unsafe` lives in the loader crate only.
- **The loader never blocks the client.** The worker connects after detecting the build and sends `hello` and `status`. Opening the pipe does not wait; it tries five times (0, 0.5, 2, 5 and 15 s apart) on its own thread and then gives up quietly, with one line in `loader.log`. A client started without a proxy runs as before.
- **The proxy logs one line per loader connection:** `loader connected: build 0.1.0.2208, hash …, UI layer on (loader 0.6.0, pid …, detected in … ms)` ("UI layer off (unknown client build)" when no table matches).

### Finding functions

**AOB signatures** (`crates/phoecord-loader/src/aob.rs`): a byte mask with `??` for addresses and offsets. A signature counts as found only if the match is **unique**.

```toml
# signatures/phoenix.toml (public, compiled in)
[build."0.0.123"]              # version from exe resources + .text hash
theme_palette   = { aob = "48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 48 8B D8", rip = 3 }
settings_tabs   = { aob = "...", rip = 3 }
message_render  = { aob = "..." }
```

Process: Ghidra/IDA + the open GPUI (Zed) sources → find the function → make the signature robust (anchor on strings and on calls into GPUI crates, not on Discord's inlined code) → test on a `.text` dump of two adjacent builds. Signatures live apart from the code and update without rebuilding the loader.

**Where tables come from (2.2.10, ruling 2026-11-27).** The tables are public: `signatures/phoenix.toml` is compiled into the loader and `phoecord` (`signatures::BUILTIN`) and reaches users with PhoeCord's signed updates. `%LOCALAPPDATA%\PhoeCord\signatures` is read on top: a table there replaces the compiled-in one of the same build key (a hot-fix, `phoecord signatures install`). The loader, `phoecord check` and the Phoenix launch choice all read them through `SignatureSet::load_with_builtin`.

### Surviving a new Discord build (2.4.30)

What broke from 0.1.0.2498 to Discord 2.0.x, and the second route each chain got, so one lost anchor costs one locator, not a subtree:

| Chain | What broke | Second route |
|:---|:---|:---|
| HTTP transport → `http_send`/`poll`, allocator, `frame_schedule`, `app_notify` | the anchor string is copied into 21 code units | the one loader a `dyn Transport` vtable holds as its first method |
| GPUI builders → layouts, styles, modal, overlay, clickable, folder grid | the tester sign-in button is gone | the Phoenix sign-in button; `on_click` told by its `Rc` handler store; the call after `ActionRow` followed through a jump |
| `mana_html::…` type names (text fields, modal) | the crate is renamed `leyline` | `fields::renamed` tries every known name |
| `App::notify` | no argument reshuffle | its two `u32` arguments spilled side by side |
| handler `Ok` word | a 51/32 vote | the gateway sender's own `Ok` tag settles it |
| settings label, visibility guard | a second `PHOENIX` loader; the guard past a flag test | packed name and id; the sidebar's callees scanned deeper |
| forward switch, emoji check | inlined | the inlined check is matched in place |
| quick reactions | no longer under the chat list | the default reactions' `&str` table |
| message menu, GIF picker | more loaders of the anchor | every loader tried, the one that decodes kept; a second string |
| view renders (`*_render`) | one AOB per view, per build | `views::view_render`: the type name, the closures the code naming it builds, the one whose `call_mut` borrows the entity (two GPUI `app.rs` panics) and hands its long call's output slot to an `into_any_element`; the loader takes it before the table (16 of 20 on 0.1.0.2498, 17 on 2.0.x; the rest fall back) |
| relationship tallies → pending counts, Home count and badge, NoPendingCount | Canary 2.0.102037 memoizes each tally in a small wrapper | the tally one call further, through the wrapper |
| `Window::present`, `Window::refresh` | present sets its cell to a flag; `set_dirty(&self)` takes the invalidator's field; the draw sits in a step of its own | the cell set from a register; the field's address (`WindowRefresh::by_ref`, the loader passes it); the draw one call further |
| settings sidebar list | the list method moved to vtable slot `0xc8` | a nearer slot where no far one matches |
| user menu rows pass, DM row menu | the wrapper and the DM builder are inlined into one large caller | the pass among the calls after the builder; `dm_menu_inline`, whose DM channel the loader reads behind the fifth argument |

**Single points of failure left.** Each of these still rests on one anchor: the access gate (`desktop_access_gate_blocked`, from Canary 2.0.101917 `access gate shown blocked`, the reference mod shape; gate-only depends on it), `client_state` (`ClientStateguild_versions`), the gateway registry walk, `ManaTheme`'s type name, the settings section (`account-loading`, which 2.0.101081 already lacks), the message header (`header-app-tag` template), the member row (`member-{}-{}`), the DM row (`dm-name-bounds`), and the ~80 AOB entries of `signatures/phoenix.toml` with the loader's per-build layout tables (`switch`, `settings_page`, `settings_sidebar`, `view_layout`, `context_menu`, `image_zoom`, `input`, `behaviour`), which every build needs anew. When the structural locators miss, the launcher starts the build **gate-only** (`[phoenix] gate_only = "auto"`): the access bypass alone, so a new Discord build always opens. The daily build watch (`.github/workflows/discord-watch.yml`) runs `phoecord sigs` on Discord's newest build of each channel and opens an issue with the misses.

### Hooks and themes

- **Hooks**: inline detours (`retour` or our own trampoline), installed with threads suspended, removed on unload.
- **Themes**: GPUI draws from a palette (`Hsla` colours in the theme struct). A hook on fetching the active theme replaces palette values from the user's `theme.toml`. If Phoenix turns out to load themes as data (as Zed does with JSON), no hooks are needed: the theme is just a file. Stage 2.1 matched no `GlobalTheme` or `ThemeColors` symbol by name, so which of the two applies is still open (2.3.1).
- **Settings tab**: a hook on the user settings section render adds PhoeCord's page under the developer page, as text and the client's own switch rows with PhoeCord's click (an entry of its own in the sidebar is not made); settings are read and written over IPC to the proxy on the proxy transport, and from `config.toml` directly when Phoenix runs in-process (2.2.8). The page itself is plain data built by `phoecord_loader::ui::settings` (manifests, `SettingSpec`s and the config in, a `Page` out; user edits checked against the manifests and saved through `Shared::persist`), so the native page only draws it; in-process it is wired to the loader's own `Engine` (`engine_page`, `engine_commit`); on the proxy transport the plugins come over the loader IPC (`plugins.get` → `plugins.list`, split into lines under the IPC's line limit, labels translated by the proxy) and an edit is written to `config.toml` (`ipc_page`, `file_commit`), which the proxy reloads live.
- **Where UI hooks attach** (proposed from the GPUI notes, [`re/gpui-lifecycle.md`](re/gpui-lifecycle.md)): the exit of `DiscordApp::render` for overlays and toasts, `MenuView::render` for context menus, and the router and workspace regions for tabs and panels.
- **Other context menus (2.3.11, live: user and channel; server hooked).** The user, channel and server menus are built the same way, each with its own copy of the append helper. Their ids come from the anchor entry's own click handler: its closure captures what the menu is for ("Block": server, channel, user; "Copy Link": the channel; "Mark As Read": the server). A plugin picks the menu with `MenuEntry::menu` (`kind` in `[[menu]]`) and gets `UiEvent::UserMenuAction`, `ChannelMenuAction` or `ServerMenuAction` (ruling 2026-11-27). An entry appended right after a menu's first entry is not drawn, so the anchors are later entries. Signatures: `user_menu_push` / `user_menu_after_anchor`, the same for `channel` and `server`.
- **Message context menu (2.3.5, live).** The right-click menu and the "..." button share one build function, rebuilt on every frame while the menu is open; each entry is a record in a `Vec` with its own `SharedString` label and `Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>` handler. `hooks::context_menu` (named `message_menu` until 2.3.11 added the other menus) detours the helper that appends a record and, right after the native "Copy Message Link" entry, appends one record per plugin entry: a copy of that native record with PhoeCord's label, element id and handler (an `RcBox` PhoeCord keeps forever, a vtable whose call slots are its own). The build function's `call` is pointed at a stub that records the menu's channel and message ids, so a click becomes `UiEvent::MenuAction` for the declaring plugin: through `Engine::menu_action` in an in-process launch, over the loader IPC (`menu.get` / `menu.items`, `ui.event` `menu_action`) through the proxy otherwise. The build function's own entry is left alone: the reference mod has a jump there. **Conditions (2026-12-13).** A message-menu entry may declare `MenuEntry::when` (`own_message`, `has_images`, ...); `MenuItem::when` carries it to the loader (`menu.items` `when`, absent = always), which draws the record only on a message the condition holds for, decided in `offered` through `hooks::menu_gate` before the record is appended, on every frame, from a copy it keeps: the engine feeds `phoecord_core::message_facts` (flags per message id: from the gateway and from the history, pins and search the client loads) while a running plugin has a conditioned entry, the proxy pushes each flag as an id set over the `menu.gate` push (`Kind::OwnMessages`, `WithImages`, ...), and an older proxy is asked per target (`menu.show.get`, an unknown code is answered "show"). A message never seen fits no condition, so its conditioned entries are left out and never flicker; an unconditioned entry is always drawn. Three signatures per build: `message_menu_push`, `message_menu_after_anchor`, `message_menu_build_call`.
- **Deleted messages**: `MessageLogger` keeps the message and draws it as Vencord's does (the reference mod `message-logger` underneath, 2026-12-13). Where the loader's row hook runs in the same process (`Marks::show_in_rows`), the plugin drops the deletion and the row (`hooks::row_ui`) draws a red tint as the row's lowest layer (`deleteStyle` `overlay`, the default) or red text (`text`), with no "Deleted" line; earlier versions of an edit are shown (`inlineEdits`) or behind a "History" link, in the row right under the message's body (`editStyle` `below`, small and muted) or right above it (`above`, Vencord's look, at the text's size and faded), a deleted message can fold into one line (`collapseDeleted`). Through the proxy the loader subscribes to the plugin's marks (`logger.sub`) where its row hooks know a row's message (on 2.0.x they wrap the reference mod `MessageRow::render`, the id at the offset its locator decodes), and the proxy's plugin then behaves as in-process; with no subscribed loader the deletion becomes an update with those lines written into the text as Discord markup. On 2.0.x the row's text is made only when GPUI lays the row out, so `hooks::message_body` finds the body's view element in the row and writes what the row asked for into the body's own element when a body closure renders it, and `hooks::body_tint` puts the red into the body builder's text colour. A deleted row also gets a cover of red at 25% over all its content (`Composed::cover`, `hooks::row_ui`'s `COVER_ALPHA`), pushed into PhoeCord's own root `div` so the pictures the client draws in views of their own are red too; no picture is wrapped in its own slot (that crashed the client with "must call prepaint before paint", fixed 2026-12-16, `hooks::media_tint`), so a GIF or video, drawn by its own player after the cover, keeps its colours. Your own deletion goes through Phoenix's pending message actions, not the gateway: `hooks::pending_delete` gives the delete up so the row stays and the gateway's `MESSAGE_DELETE` decides. A message deleted before PhoeCord saw it is read from Phoenix's own cache (`phoecord_transport::phoenix_store`, read-only), as the reference mod does. A kept message never carries mentions, so it never pings.
- **The account area's panel stack (1.0.5).** The voice, activity and account panels sit in one stack (`user-panels`). Two inline hooks found structurally (`user_panel_render`, `user_panel_wrap`; `hooks::user_stack`) pin PhoeCord's pieces onto the finished stack `Div`, so they are laid out against the stack, not the window: CallTimer's time (from the stack's top right, moved down for a stream's panel and for the Spotify card's room) and SpotifyControls' card, which makes its own room first in the stack's children. The overlay on `PanelView`'s root at fixed pixels stays as the call time's fallback. Windows Canary 2.0.101917 returns the stack `Div` itself, with no wrapper: there only the render is hooked, and the pieces go onto the `Div` in its return slot once it is back.
- **The DM list's order (PinDMs).** A detour on the function that returns the DM list's channel ids gives the client a reordered copy (categories, pinned DMs, a collapsed category's rows moved to the end so no gap stays under its header). The client takes a new order only in a forced sync, which it runs when its DM data changes, so a change of the categories makes `hooks::lists` force the sync step once on the next layout (`dm_list_sync`).
- **Shipped themes update themselves (1.0.5).** At start the loader (`ui::themes::refresh`) overwrites a shipped theme file (Default, High Contrast, Light) with PhoeCord's new text when the user has not edited it (it equals what PhoeCord last wrote, kept in a record next to the files), the active file too while it is still a copy of it; an edited file is kept and `loader.log` says so once.
- **A complete `READY` for plugins that need it.** The proxy empties the cached versions in `IDENTIFY`'s `client_state` (`phoecord_transport::full_ready`) so the gateway sends every guild in full, every DM when PinDMs or ReadAllNotificationsButton is on, and every read state (`read_state_version` 0) when ReadAllNotificationsButton is on; without that Phoenix's own cache hides most of them from the plugin (#782).
- **Element IDs for CSS themes (a hook put in and taken out at run time).** Porting a CSS theme's element rules (Midnight's islands) needs the IDs Phoenix lays its containers out with; Phoenix has no DOM. While `phoecord theme elements on` holds, `hooks::element_ids` detours GPUI's container layout (`Window::with_image_cache` around `Div::request_layout`'s body; `locate::elements`, adapted from the reference mod's element rules) and counts, for each container with a named ID, its path: the names on the window's element ID stack from the root down, `div` for each container laid out between them without an ID. It is the first hook that goes in and comes out while Discord runs, from a watcher thread with the other threads held (`hook::HookSet`), and the first that passes on a function it does not know the signature of: every argument place as it came (on Win64 a naked stub reads `rcx`, `rdx`, `r8`, `r9`, `xmm0`-`xmm3` and four stack places into one struct and a second puts them back, both with unwind info; on System V and arm64 eight integer and eight float registers), the locator having checked that the function reads no more. It only reads: no style, child or argument changes, so layout runs as without it; a panic in the reading turns it off for the run. The CLI and the loader talk through two JSON files in PhoeCord's data folder (`element-ids-control.json`, `element-ids.json`), not the pipe, which the in-process launch does not have. For the layout behind each path the recorder also keeps, per path, the container's place among its parent `Div`'s children, the essentials of the base style Discord gave it (read from the boxed `StyleRefinement` through the decoded `StyleOffsets`, before any element rule writes it) and its bounds: the `LayoutId` the container layout returns is kept, and on Windows a second detour, on GPUI's `TaffyLayoutEngine::layout_bounds` (structural `layout_bounds`), in only while recording, reads the absolute bounds the original returns when an element's prepaint asks for them (`phoecord theme elements tree`). It too only reads; a panic in it turns the bounds off for the run. 
- **Element rules (CSS for Phoenix's elements, hooks put in and taken out with the theme).** A theme's `[elements]` CSS (`theme::elements`, the reference mod reader; `docs/element-rules.md`) is applied by `hooks::element_rules`, the reference mod engine: the recorder's container layout detour, shared and in while either needs it, writes each matching rule into the `Div`'s base or hover `StyleRefinement` box as its layout begins, before Discord reads it (never after prepaint), and adds `::before`/`::after` as children of their own built with the client's element builders; `Svg`'s layout and the layout request take `svg` and `node` rules; `Window::paint_glyph`/`paint_image`/`paint_svg`/`paint_quad` get a changed copy of their colour, corners or quad for `::text`/`::image`/`::icon`/`::box`. The locators are `locate::elements::element_rules` and `locate::paint` (the reference mod's, `Targets::element_rules`). Each theme load publishes the rules with a generation number the hooks check on Discord's UI thread, and puts in only the hooks they need. `@font-face` files go to `TextSystem::add_fonts` on the UI thread and Discord's families are mapped in a `resolve_font` detour. Any failure turns element rules off for the run; the palette is untouched.

### Degradation

| What happened | What PhoeCord does |
|:---|:---|
| Unknown client build | The UI layer stays off, network plugins work, a notice says "UI plugins are waiting for a signature update" |
| A signature is missing or ambiguous | Only the feature that depends on it is disabled |
| A panic in a hook | The hook is removed, the error is logged; the client keeps running |
| The proxy is not running | The loader does not interfere with the client and intercepts nothing |

Which entry points and UI features run is decided in one place, `phoecord_loader::plan`, from the locator results: an unknown build is proxy only without UI, and a failed locator costs its own entry point or feature. Two entry points also depend on another one: `on_response` on `on_request` (it needs the method and route), `on_send` on `on_dispatch` (one gateway connection). `on_dispatch` does not depend on `on_send`, because Phoenix may have no send function to hook. `transport::InProcessTransport` asks the plan before every entry point; the detours of 2.2.2–2.2.4 call it.

---

## Installer and releases

- **GUI toolkit: [egui](https://github.com/emilk/egui) (`eframe`).** Pure Rust, one small static binary, mature on Windows, macOS and Linux, no runtime to install. GPUI was considered for practice before Phase 2, but it is heavier and its API still moves; GPUI knowledge comes from the research stage (1.6) instead. The GUI is a thin layer over `phoecord-installer`, so the toolkit can change later without touching install logic. Cyrillic needs an embedded font with Cyrillic glyphs (egui's default font has none). Look: a dark red theme, tabs and motion (egui's `animate_*` helpers with custom easing); the first screen is the terms of use, which must be accepted before anything is installed.
- **Install log and rollback.** Every change outside plain files goes through the `System` trait; each step is appended to `install.log` only after it succeeds, and uninstall undoes the log newest-first, so it never removes what PhoeCord did not create.
- **Loader step (1.5.6, Windows, opt-in).** `phoecord setup --loader` logs the choice (`LoaderWanted`: channel and channel folder) and copies `version.dll` from next to the `phoecord` binary into the newest `app-x.y.z` folder (`phoecord-installer::loader`). Ownership is by content: each copy is logged as `LoaderCopy` with the SHA-256 of what was written; a `version.dll` already in the target whose hash PhoeCord did not record for that file is foreign and is refused, never overwritten. Reconcile: `ensure_loader` runs first in `phoecord run` (the autostart path) and `phoecord launch`, before the client starts, and copies the DLL into a new `app-x.y.z` after a Discord update; it is idempotent, does nothing without the opt-in, and turns every problem into a logged warning instead of failing the command. Uninstall removes every logged copy (old app folders included) that still holds bytes PhoeCord wrote, and keeps a file that was replaced since. On Electron clients the loader only forwards to the system DLL: the UI layer stays off there.
- **Packages per OS (2.4.5, rulings Q1–Q3).** One installer per OS, built by `.github/workflows/package.yml` from `crates/phoecord-installer-gui/Cargo.toml`: Windows gets the NSIS setup `.exe` only (per-user, no administrator prompt; the WiX `.msi` was dropped), macOS `PhoeCord.app` in a `.dmg` (arm64 only since 0.10.1; Intel Macs build from source), Linux a `.deb` (cargo-packager) and an `.rpm` (cargo-generate-rpm), x86-64, built on Ubuntu 22.04 for its older glibc and test-installed in CI on Ubuntu and in a Fedora container. Every package carries both binaries side by side, the window (`phoecord-installer`) and `phoecord`. The Windows setup also carries the loader, in `loader\version.dll`: never next to `phoecord.exe`, where the DLL search order would load it into PhoeCord's own programs; `loader::default_source` looks next to the binary first (the release `.zip`, a build from source), then in `loader\`. macOS has the network layer only; on Linux the Phoenix loader (`libphoecord_loader.so`, `LD_PRELOAD`, 3.4.3) starts and reports to the proxy but hooks nothing yet (3.4.4 is in review), and the packages carry it; the in-process transport is Windows-only, and the Phoenix logic itself (`phoecord launch --channel phoenix`, the transport choice and its cache, the "Discord Phoenix (PhoeCord)" shortcut, the window's Phoenix toggle) is task 2.2.8; the packages ship whatever `phoecord` and the window do.
- **The Windows setup is PhoeCord's own NSIS template** (`assets/installer/nsis/installer.nsi`, a marked copy of cargo-packager's, MIT). Before it copies files it runs `phoecord stop` and then ends any `phoecord.exe` still running, because a running binary is locked (Q7). Removing PhoeCord in Windows' Installed apps runs `phoecord uninstall` first, so the CA, autostart, shortcuts and loader copies go too (Q6); the reinstall page passes `/UPDATE` to the old uninstaller, which then keeps them. On macOS and Linux the OS has no such hook: press Uninstall in the window (or run `phoecord uninstall`) before removing the app or the package.
- **Automatic updates (2.4.5, rulings Q4, Q5, Q7; `phoecord-installer::update`).** At most once an hour: in the background of the window and of `phoecord run`, and at the start of `phoecord launch` (a download that is already there is installed first when no Discord runs; the lookup itself runs a few seconds after the client has started, with a 5 second budget, so Discord's start is never held), PhoeCord reads this repository's GitHub release list, takes the newest release that is not a draft, not a prerelease and has no `-` in its tag, and, if it is newer, downloads the file for this kind of install (setup `.exe`, `.dmg` for the Mac's architecture, `.deb` or `.rpm`, told apart by where the binary is and whether dpkg knows the package) and the release's `SHA256SUMS` with its minisign signature `SHA256SUMS.minisig` into `<data>/updates/`. The signature must verify with the public key compiled in (`crates/phoecord-installer/update-key.pub`) and carry the trusted comment `phoecord <version>` of that release. A build without a key, a missing or bad signature, a missing file, a missing or incomplete `SHA256SUMS`, or any hash mismatch is refused; the reason is kept in `updates/state.json` and shown in the window's Settings. The download is hashed again and installed at the next start of the window or of `phoecord run`, never mid-session: Windows runs the setup silently (`/S`, `/R` restarts the window, `/LAUNCHPROXY` restarts `phoecord run` when autostart is on), macOS swaps the `.app` from the mounted `.dmg` and restarts the proxy (launchd's KeepAlive starts the new binary), Linux runs `pkexec dpkg -i` / `pkexec rpm -U` from the window only (`phoecord run` has nobody to type the password, so it says so and waits). On Windows the proxy is stopped before files are replaced; on macOS and Linux the files of a running program can be replaced, so the proxy is stopped after, which makes the service start the new binary. Since 2026-12-11 `phoecord launch` (the shortcut) also installs a ready download before it starts the client when no Discord runs: the setup gets `/LAUNCHCLIENT` and starts the same launch through the new build (`phoecord resume-launch`, also after a failed install); a running `phoecord run` looks again every hour and installs once no Discord runs and no loader is connected. The next start records the update as applied and the window says what changed once; on Phoenix the loader shows a toast once ("updated to", with the release link) and once per version while a download waits (`phoecord-loader::ui::update_notice`). CLI archives and builds from source are only told that a release is out. `phoecord upgrade` checks and downloads now. The setting is `[update] auto` in `config.toml` (default on) and a switch in Settings. The binaries are unsigned, but `SHA256SUMS` is signed offline by the owner (audit A1 of 2.4.6), so a compromised GitHub account or release cannot ship an update. `release.yml` leaves a draft; the owner checks, signs and publishes it with `scripts/sign-release.ps1`, so a copy never sees a half-uploaded or unsigned release.
- **The supported Discord build (2.4.22 b).** `signatures/discord.json` names the Phoenix build PhoeCord's signatures were checked on, per OS, and Discord's own `full.distro` package of it per OS and CPU (URL, SHA-256, size). It is compiled in (`phoecord_loader::supported::BUILTIN`); the app reads the current one from this repository's `main` (`MANIFEST_URL`) and falls back to the built-in copy. A manifest is accepted only whole: every package must be `https://` on Discord's download host (`dl.discordapp.net`, `dl2.discordapp.net` and their subdomains), with a 64-digit SHA-256 and a size up to 1 GiB. The app's Install tab compares the installed Phoenix (its version resource) with it and, when Discord is older, offers Discord's package: downloaded in 4 MB ranges into `<data>/discord/` (resumed after a cancel or a broken connection), hashed while it downloads and checked before anything is unpacked, unpacked from its brotli tar (regular files under `files/` only; any path that would leave the folder refuses the package), and moved into Phoenix's folder only while Discord is closed, by "Install now" or at the next `phoecord launch`, each replaced file kept aside until every file is in. A newer or unreadable installed build is never replaced; nothing downloaded is run, and the package is installed exactly as Discord's server sent it. The loader logs one line when the running build is not the supported one. Patching the client's build expiry is not done (owner's decision pending).
- **No code signing.** PhoeCord ships unsigned, like Vencord's installer (Vencord cites a cost of over 300 € a year). Users get a SmartScreen warning on first run; releases carry `SHA256SUMS` from reproducible CI builds and a README note on the warning. Because a proxy `version.dll` next to the client is a pattern antivirus engines watch, the loader is submitted to Microsoft Defender's false-positive portal with each release.

## Localization

The app ships in **English** first; **Russian** is the first translation (ROADMAP 1.7). Docs and code comments stay English-only.

- Format: [Fluent](https://projectfluent.org/) (`fluent-bundle`), one `.ftl` file per crate and language: `crates/<crate>/i18n/{en,ru}/main.ftl`.
- Language choice: `language` in `config.toml`, defaulting to the OS language, falling back to English for any missing key.
- What is translated: CLI output, installer GUI, notifications, the in-client settings tab, slash command descriptions. Log lines stay English.
- Plugins: `Host::t(key, args) -> String` (additive, `API_VERSION` stays 1; the default returns the key) answers from the calling plugin's own bundle in the user's language (`--lang`, `language`, OS language, `en`), then from its English bundle, then with the key. `args` are string values for `{ $name }` placeholders. A WASM package ships `i18n/<lang>.ftl` next to `plugin.toml` (loaded with the package and on every hot reload; WIT `host.t`, no right needed). A built-in plugin ships `crates/phoecord-plugins/i18n/<lang>/<plugin id>.ftl`, one file per plugin, listed in `phoecord_plugins::I18N`. The proxy keeps them in `Shared::strings` (`phoecord_i18n::PluginStrings`). `/phoecord` answers are built while the `commands` plugin runs, so their keys live in `commands.ftl`.
- CI checks that every key in `en` exists in `ru` (missing keys fail the build once 1.7 lands).

---

## Security model

- A local CA per install, name-constrained to Discord's domains; the key never leaves the computer ([`SECURITY.md`](../SECURITY.md)).
- The proxy is loopback-only; only hosts on `intercept` are decrypted.
- WASM plugins run in a sandbox with explicit rights in the manifest; native plugins are only built-in ones or ones the user installed by hand.
- The loader loads the real system DLL only by full path from `System32`, so it never becomes a DLL hijacking point itself.
- No telemetry; `NoTrack` is on by default. The one request PhoeCord makes on its own is the daily update check to GitHub (`api.github.com`, then the release files), which tells GitHub the user's IP address; `[update] auto = false` turns it off (2.4.5, Q5).
