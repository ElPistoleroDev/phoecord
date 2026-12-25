# Phase 2. Phoenix Canary release: plan for people

The work plan from Phoenix Canary to v1.0, written 25.11.2026 at Nanda's request. Goal: PhoeCord works inside Desktop Phoenix through an in-process transport, with a theme engine, in-client settings, and full Vencord parity — network and visual plugins, panels and themes.

> The plan is closed and kept as history; its rulings are in [`ai/ledger.md`](ai/ledger.md).

## Status

**Closed 25.12.2026** (owner), release 1.5.11: **79 tasks: 75 closed, 3 moved to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md) (2.3.18's rest, 2.4.16, 2.4.24), 1 closed without its check (2.4.8). Nothing is open.**

- **v1.0** was released as `1.0.0` on 12.12.2026 (2.4.7). What each release brought: [`docs/releases/`](../releases/) and [`docs/CHANGELOG.md`](../CHANGELOG.md).
- **2.4.34** (ken), the locators new builds missed, closed as the last one: merged 2026-12-24 (#1292), in 1.5.10. What builds from 2.0.102215 on miss are tasks of [Phase 3](../phase-3/README.md), stage 3.5.
- **2.5.1**, the live checks after the release, is closed (owner, 2026-12-13 and 2026-12-15); what was not checked stays unchecked. What was seen is noted under stage 2.5. Checks left on newer plugins stand in their row in `docs/phase-2-plugins/`.
- **Elsewhere:** plugins written from scratch and macOS (P.89, P.92, P.93) in [`docs/phase-2-plugins/`](../phase-2-plugins/README.md); Linux (stage 3.4) in [`docs/phase-3/`](../phase-3/README.md).
- **Known:** Phoenix's `READY` is partial (the proxy forces a full one); Discord's access screen blocks some accounts, PhoeCord passes it itself since 2.4.26.

The rulings behind the closings (2026-11-29: checks after the release; signatures unique on the current build and masked, [#232](https://github.com/Nanda070/phoecord/issues/232)) are in [`docs/DECISIONS.md`](../DECISIONS.md).

## Decisions

WASM plugins; no code signing; GPL-3.0-or-later, plugin SDK MIT; Phoenix is reached by a launcher with the proxy as fallback; the latest Stable and Canary are supported. All rulings: [`docs/DECISIONS.md`](../DECISIONS.md).

## Open questions

The engineering questions were answered or dropped with the plan. One stays for the owner:

10. **Terms and risk.** Injecting into Phoenix is a Terms question for the owner. (not engineering)

## Who does what

| | Nanda | ken | buslan | matvee | jinjer | meeeooooowwwwwww |
|:---|:---|:---|:---|:---|:---|:---|
| Area | RE for Nanda's own tasks and a contributor's (ken, buslan, matvee and jinjer do their own, rulings 2026-11-29, 2026-11-30 and 2026-12-03); decisions, Plugin API, security, release, review and merging | proxy, transport, wire format, degradation; his own RE in his own Ghidra | discovery, tooling, installer, signatures, UI hooks | locators, UI hooks, theme engine | user names, themes picker, media (2.3.18); his own RE in his own Ghidra | chat input, channel and server lists, theme plugins; his own RE in his own Ghidra (ruling 2026-12-05) |

Owners are in the task tables below. One PR delivers a whole task (ruling, 2026-12-01). Every developer does the RE for their own tasks; Nanda does it for a contributor. Plugin API changes are made by Nanda only.

## Open tasks

None: this plan is closed. New work goes to [Phase 3](../phase-3/README.md).

## Tasks

**This table is the only place task status is tracked.**

### Stage 2.1. Phoenix reconnaissance · `0.7`

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **2.1.1** 🔴 | Phoenix discovery: install paths on Windows and Linux, update `discover` module, `phoecord launch --channel phoenix` | Nanda | ✅ done |
| **2.1.2** 🔴 | Binary inspection: PE headers, import table, DLL search restrictions, dependent-load flags, update scheme | Nanda | ✅ |
| **2.1.3** 🔴 | Proxy behavior: does Phoenix honour `HTTPS_PROXY`, the system proxy, the system CA store; does it pin | ken | ✅ done, 2026-11-27 |
| **2.1.4** 🔴 | Gateway wire format for the proxy fallback: encoding (JSON / ETF), compression (zlib / zstd), new events and fields | ken | ✅ done |
| **2.1.5** 🔴 | Locate the HTTP transport in the binary: `ReqwestTransport::send`, the vtable, type layouts, allocator shims | Nanda | ✅ done |
| **2.1.6** 🔴 | Locate the Gateway registry: per-domain tables, seed events, handler ABI, READY handling; search for outgoing send | Nanda | ✅ done |
| **2.1.7** 🔴 | Loading path decision and prototype: sideload vs launcher; hook timing test | Nanda | ✅ done, 2026-11-26 |
| **2.1.8** 🔴 | Proxy reach decision and fallback: option 1 / 2 / 3 from `ARCHITECTURE.md`; implement the chosen path | ken | ✅ done, 2026-11-26 |
| **2.1.9** 🟡 | Recon report with all findings, decisions for 2.2–2.4; update `ARCHITECTURE.md` | matvee | ✅ done, #117 |
| **2.1.10** 🟡 | Gateway fixtures without personal data (was 1.1.9): READY, GUILD_CREATE, MESSAGE_*, PRESENCE_UPDATE, TYPING_START from a throwaway account, both encodings, scrubbed | Nanda (from matvee, 2026-11-30) | ✅ done, 2026-12-01, #270 |

### Stage 2.2. Reverse engineering and AOB signatures · `0.8`

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **2.2.1** 🔴 | Ghidra / IDA project on Phoenix Canary: GPUI symbols imported from the reference build (1.6) | Nanda | ✅ done |
| **2.2.2** 🔴 | HTTP transport hook: inline entry on `send`, vtable swap for `poll`, allocator-safe body replacement | ken | ✅ done, 2026-11-29, #232 |
| **2.2.3** 🔴 | Gateway registry detours: per-event handler swap, `Engine::on_dispatch` wiring | ken | ✅ done, 2026-11-29, #232 |
| **2.2.4** 🟡 | Outgoing gateway hook (if found in 2.1.6): `Engine::on_send` wiring | ken | ✅ done, 27.11, #224 |
| **2.2.5** 🔴 | Typed locators (`Found<T>`) for decoded structures: struct sizes, field offsets, handler ABI | matvee | ✅ done, 2026-11-29 |
| **2.2.6** 🔴 | `phoecord check <exe>`: run all locators against a binary, CI on `.text` dumps | Nanda (from matvee, 2026-11-29) | ✅ done, 2026-11-29 |
| **2.2.7** 🔴 | In-process transport wired to `Engine`: REST and Gateway through the hook layer, `Effects` delivery | ken | ✅ done, 2026-11-29, #232 |
| **2.2.8** 🔴 | Phoenix installer and transport choice: `phoecord launch` picks in-process (no proxy) or proxy per launch from a cached signature check, shortcut, reconcile after Phoenix updates, uninstall | Nanda | ✅ done, 2026-11-27, #120 |
| **2.2.9** 🔴 | `phoecord check` run and fixed on each new Phoenix build (was "every signature verified unique on two adjacent builds") | buslan | ✅ done, 2026-11-29, #232 |
| **2.2.10** 🟡 | Signature updates without rebuilding the loader; hot-fix path for TOML AOB entries | Nanda | ✅ done, 2026-11-27 |
| **2.2.11** 🔴 | Loader check inside Discord Canary (was 1.5.9): one worker per start, in-memory hash equals the file's, under 20 ms, `loader connected` in the proxy log, clean uninstall | ken | ✅ done |

### Stage 2.3. UI hooks and theme engine · `0.9`

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **2.3.1** 🔴 | Theme engine: `theme.toml` → GPUI palette, live switching | matvee | ✅ done, 2026-12-01 |
| **2.3.2** 🟡 | 3 built-in themes + import of Vencord themes where they translate to a palette | Nanda | ✅ done, 2026-11-27 |
| **2.3.3** 🔴 | PhoeCord settings tab in Phoenix: plugins, settings, install / remove packages with rights shown, en + ru | ken | ✅ done, 2026-11-30 |
| **2.3.4** 🔴 | MessageLogger UI: deleted messages struck through, edit history on hover | Nanda (from matvee, 2026-11-29) | ✅ done, 2026-11-30 |
| **2.3.5** 🟡 | Message context menu: plugin action entries in right-click and `...` menus | Nanda | ✅ done, 2026-11-27 |
| **2.3.6** 🟡 | Optimistic delete hook: `Store::delete_message` visible to plugins (MessageLogger sees local deletes) | Nanda | ✅ done, 2026-11-27 |
| **2.3.7** 🔴 | Degradation verified: unknown build → network only, no crashes; missing signature → that feature off only | ken | ✅ done, 2026-11-26 |
| **2.3.8** 🟡 | CDN picture hook for USRBG and Decor (was 1.2.14's blocker): native avatar/banner loading by hash, not a REST route | Nanda | ✅ done, 2026-11-30 |
| **2.3.9** 🟡 | FixImagesQuality's default mode on Phoenix (was 1.2.15's open part): images in chat at original resolution through the picture-loading path of 2.3.8 | Nanda | ✅ done, 2026-11-30 |
| **2.3.10** 🔴 | Generic view-render wrap and message-row accessories | Nanda (from matvee, 2026-11-29) | ✅ done, 2026-11-30 |
| **2.3.11** 🔴 | Every context menu | Nanda | ✅ done, 2026-11-27 |
| **2.3.12** 🔴 | Modals | Nanda (from jinjer, 2026-12-03; before that matvee) | ✅ done, 2026-12-03 |
| **2.3.13** 🔴 | User names | jinjer (from matvee, 2026-12-03) | ✅ done, 2026-12-04, #286 |
| **2.3.14** 🔴 | Profiles | Nanda (from matvee, 2026-11-29) | ✅ done, 2026-11-30 |
| **2.3.15** 🔴 | Chat input | Nanda (Claude session; from meeeooooowwwwwww, 2026-12-07) | ✅ done, 2026-12-07, #337 |
| **2.3.16** 🔴 | Voice and audio | buslan | ✅ done, 2026-12-04 |
| **2.3.17** 🔴 | Account panel | buslan; SpotifyControls by Nanda (Claude session, 2026-12-07) | ✅ done, 2026-12-07, #331 |
| **2.3.18** 🔴 | Media | jinjer (the rest, from buslan, 2026-12-07); parts 1–4 buslan | ➡️ moved to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md) |
| **2.3.19** 🔴 | Channel and server lists | meeeooooowwwwwww (from buslan, 2026-12-05) | ✅ done, 2026-12-05, #299 |
| **2.3.21** 🔴 | Overlay | Nanda (from matvee, 2026-11-29) | ✅ done, 2026-11-30 |
| **2.3.20** 🔴 | Client behaviour patches | buslan | ✅ done, 2026-12-01 |
| **2.3.22** 🔴 | Themes picker | jinjer (from matvee, 2026-12-03) | ✅ done, 2026-12-03 |
| **2.3.23** 🔴 | Toolbox | buslan | ✅ done, 2026-12-05 |
| **2.3.24** 🔴 | PhoeCord's own section in Phoenix's settings sidebar: PhoeCord, Plugins, Themes, Backup & Restore. | Nanda | ✅ done, 2026-12-01, #271 |

### Stage 2.4. Release v1.0 · `1.0`

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **2.4.1** 🔴 | The network parts of the top plugins on Phoenix (split from 2.4.9, ruling [#232](https://github.com/Nanda070/phoecord/issues/232)). | ken | ✅ done, 2026-11-27 |
| **2.4.9** 🔴 | The UI parts of the top plugins on Phoenix (split from 2.4.1, ruling [#232](https://github.com/Nanda070/phoecord/issues/232)). Image and modal parts are 2.4.10. | ken (UI), Nanda (backend) | ✅ done, 2026-12-03, #252 |
| **2.4.10** 🔴 | Image and modal UI of the top plugins (split from 2.4.9, ruling [recon #6](https://github.com/Nanda070/phoecord-recon/issues/6)). | ken | ✅ done, 2026-12-04, #278 |
| **2.4.11** 🔴 | The top plugins' UI that waits on nothing (split from 2.4.10, ruling 2026-12-03) | ken | ✅ done, 03.12, #275 |
| **2.4.12** 🔴 | A safe GPUI image element (ruling 2026-12-03) | ken | ✅ done, 03.12, #277 |
| **2.4.13** 🔴 | Message-row plugins: MessageClickActions, ReplyTimestamp, ShikiCodeblocks, ShowTimeoutDuration, UserMessagesPronouns (ruling 2026-12-04) | Nanda | ✅ done, 2026-12-04 |
| **2.4.14** 🔴 | Context-menu plugins: BetterRoleContext (removed 2026-12-13), CopyUserURLs, ReverseImageSearch (ruling 2026-12-04) | jinjer | ✅ done, 2026-12-04, #285 |
| **2.4.15** 🔴 | Theme plugins: ClientTheme, FixCodeblockGap, NoMosaic (ruling 2026-12-04) | meeeooooowwwwwww (from ken, 2026-12-05) | ✅ done, 2026-12-09, #422 |
| **2.4.16** 🔴 | The rest of PermissionsViewer and ViewIcons: the button beside the roles and role icons; opening an avatar or banner by clicking it, as Vencord does (ruling 2026-12-04) | ken | ➡️ moved to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md) |
| **2.4.17** 🔴 | The rest of ShowConnections: the linked accounts with their icons and links, not text (ruling 2026-12-04) | Nanda | ✅ done, 2026-12-06 |
| **2.4.18** 🔴 | MessageClickActions' wiring: a click on a message row with its count and modifiers, and Backspace, reach `message_click_actions::decide` (ruling 2026-12-04) | Nanda | ✅ done, 2026-12-06, #318 |
| **2.4.19** 🔴 | The PhoeCord app's new look (`phoecord-installer-gui`). | ken | ✅ done, 2026-12-05, #295 |
| **2.4.20** 🔴 | A theme set before launch shows from the client's start. | ken | ✅ done, 2026-12-05, #295 |
| **2.4.21** 🔴 | Signatures on Phoenix 0.1.0.2498. | Nanda (each hook's owner) | ✅ done, 2026-12-07, #330 |
| **2.4.22** 🔴 | Surviving Phoenix updates: structural locators, and a supported-build manifest with a download button. Patching the build expiry is not in it. | ken | ✅ done, 2026-12-05, #295 |
| **2.4.24** 🔴 | Adding entries to the DM list and the rail. | meeeooooowwwwwww | ➡️ moved to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md) |
| **2.4.25** 🔴 | Review findings of #295, #299 and #300 (were issues #296, #297, #298). | ken, meeeooooowwwwwww, buslan | ✅ done, 2026-12-09, #295 |
| **2.4.26** 🔴 | PhoeCord passes Discord's access screen itself (owner's ruling, 2026-12-05, [ledger](ai/ledger.md)). | Nanda | ✅ done, 2026-12-05 |
| **2.4.27** 🔴 | Plugins and on-screen parts ported from existing code under EUPL-1.2 (ruling 2026-12-07). | Nanda (Claude session) | ✅ done, 2026-12-07, #340 |
| **2.4.28** 🔴 | Gateway dispatches reach the loader on the proxy transport too. | ken | ✅ done, 2026-12-09, #428 |
| **2.4.29** 🔴 | Taskbar pins of a running Phoenix start through PhoeCord (issue #416). | ken (ruling 2026-12-09) | ✅ done, 2026-12-09, #428 |
| **2.4.33** 🔴 | Server menu on 2.x: PhoeCord's entries no longer drawn twice, grouped in one submenu (issue #497). | **ken** (from Nanda, ruling 2026-12-10) | ✅ done, 2026-12-12, #631 |
| **2.4.32** 🔴 | Surviving new Phoenix builds: locators robust to drift. | **ken** (from Nanda, ruling 2026-12-10) | ✅ done, 2026-12-12 |
| **2.4.31** 🔴 | Full support of the latest Phoenix Stable and Canary (ruling 2026-12-10). | **Nanda**: the foundation first (http transport and responses, `http_send`, `http_poll`, request and response layouts, host allocator, `rust_alloc`, `rust_dealloc`, `gateway_send`, `frame_schedule`, `app_notify`, `access enforced`, `build expiry`); tables and Canary (`colour_builder`, `gateway_registry`, `settings_page`, the Canary run); media (`favorite media`, `favorite poster`, `stream quality`); the launcher and the the reference mod plugin ports. **ken**: home and friends (`pending counts`, `home count`, `home badge`, `relationship counts`, `server folder grid`, `channel row`); messages (`message context menu`, `message to_value`, `message body`, `selectable text`, `mosaic`, `composer gift`, `pane commands`, `commands`). **ctyzc**: settings (`settings label`, `settings visibility`, `settings section`, `settings sidebar rows`, `settings sidebar group`, `settings title`, `settings page changed`, `user panel`; five miss on one cause, `account-loading load matched 0 times`). **buslan**: profile (`profile roles`, `member row`, `avatar viewer`). | ✅ done, 2026-12-10, #477 |
| **2.4.34** 🔴 | The locators newer builds still missed (the rest of 2.4.32 and issue #868), Windows and Linux. | **ken**: the Linux locators (since 2026-12-22). Before: ken (ruling 2026-12-12), Claude (Nanda's session) for the rest of Stable 2.0.101652 on Windows (2026-12-16), buslan for Canary from 2026-12-17 (ruling) | ✅ done, 2026-12-24, #1292, 1.5.10 |
| **2.4.30** 🔴 | Discord 2.0.x support, build picker, gate-only start and a daily build watch. | Nanda/Claude | ✅ done, 2026-12-10 |
| **2.4.2** 🔴 | Remaining v1.0 scope: every 🌐 and 🌐 + 🎨 plugin complete, the 30 most-used 🎨 plugins, all panels | Nanda | ✅ done, 2026-11-27 |
| **2.4.3** 🔴 | Plugin API stabilization: `API_VERSION = 1` frozen, changes minor-only; additive UI events | Nanda | ✅ done, 2026-11-26, #114 |
| **2.4.4** 🔴 | Developer docs `docs/plugins/`: quick start (Rust + TS), events, rights, publishing, localization | Nanda | ✅ done, #119 |
| **2.4.5** 🔴 | Installer 1.0 for Windows; macOS and Linux with the network layer | Nanda | ✅ done, 2026-11-27, #162 |
| **2.4.6** 🔴 | Security audit of the CA, the proxy and the loader | Nanda | ✅ done, 2026-11-26, #135 |
| **2.4.7** 🔴 | v1.0 release: binaries, `SHA256SUMS`, `docs/CHANGELOG.md`; waits on Phase 2's own open tasks only, not on `docs/phase-2-plugins/` (ruling 2026-12-07) | Nanda | ✅ **released 1.0.0, 2026-12-12** (owner's ruling: 2.4.32 closed, its rest is 2.4.34) |
| **2.4.8** 🔴 | macOS check of the 0.5.1 fixes on a real Mac (was 1.4.10): no "damaged", Discord starts and updates through PhoeCord, clean uninstall | ken | ⛔ closed without the check (owner's ruling, 2026-11-26) |

### Stage 2.5. Checks after the release · after `1.0`

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **2.5.1** 🔴 | Every live check, after the release, by everyone together (ruling, 2026-11-29). | Nanda, ken, buslan, matvee, jinjer | ✅ done, 2026-12-13 |


**2.5.1 was checked live in part** (Windows, mostly Stable 2.0.101321, 2026-12-12 to 15, by the owner and ken): most of the owner's plugins work, ReviewDB and CopyUserURLs after fixes. ImageFilename, NoReplyMention, SendAndForget, MemberCount (Windows) and ServerListIndicators were seen not working and have no second check on record.

## Risks

- **Account bans.** Client modification breaks Discord's Terms. The risk is the same as Phase 1 and is stated in `docs/TERMS.md`.

## Where things are

The code: [`docs/CODE_MAP.md`](../CODE_MAP.md). Open tasks: [`docs/phase-3/`](../phase-3/README.md).
