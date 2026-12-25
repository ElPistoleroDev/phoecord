# Phase 3. After v1.0: plan for people

The work plan after the v1.0 release, written 04.12.2026 at Nanda's request. Goal: PDSTheme's full functionality inside PhoeCord's setup, credited in the program and on the site; then the `1.x` plugins until Vencord parity (stage 3.2).

> This is the plan for people. The spec, the step-by-step tasks and the ledger are in [`ai/`](ai/). If this file and [`ai/spec.md`](ai/spec.md) disagree, the spec wins.

## Status

25.12.2026, release 1.5.11: **22 tasks: 14 closed, 6 moved to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md) (3.2.1–3.2.6, ruling 2026-12-07), 1 deferred (3.4.6), 1 open (3.5.1, ctyzc).** New tasks are made in [Phase 4](../phase-4/README.md).

- **Stage 3.1 (PDSTheme in the setup):** closed; the themes tab (3.1.2) and saving as a PhoeCord theme (3.1.3) shipped with v1.0. Since 1.2.0 the tab also lists PhoeCord's own themes with Apply, Open in the editor and Delete (#908), and "Save to PhoeCord" opens no CSS save dialog (#888). Blur cannot be drawn on Phoenix (3.1.4).
- **Stage 3.2 (the `1.x` plugins):** their tasks are P.26–P.79 of `docs/phase-2-plugins/`; only 3.2.7 (USRBG, Decor) was done here.
- **Stage 3.3 (the site):** closed.
- **Stage 3.4 (Linux):** in 1.0.0, proxy-only (2026-12-12). The in-process transport on Linux, 3.4.6, is deferred (owner, 2026-12-12).
- **Stage 3.5 (new Discord builds):** what Canary 2.0.102215 lost on macOS (3.5.1, ctyzc) and on Windows (3.5.2, ken, closed). The macOS port itself was P.89, P.92 and P.93 of `docs/phase-2-plugins/`, all closed.
- **Themes made since** (built in: Midnight, Catppuccin, ClearVision, system24, Cyberpunk, Modern Glass) have no task here; see [`docs/plugins/themes.md`](../plugins/themes.md) and [`docs/element-rules.md`](../element-rules.md).

## What we get

- **A user** opens the setup's themes tab and builds a theme the way PDSTheme does it: six editors, a live Discord preview, presets, a palette randomizer, projects saved and opened as `.pds.json`, a background image and custom CSS. The result is saved as a PhoeCord theme and applied to Electron clients as CSS and to Phoenix through the theme engine.
- **PDSTheme's author** is credited in the setup, on the site and in the licence notices.

## Decisions

- PDSTheme ([github.com/PrikolProvider/PDSTheme](https://github.com/PrikolProvider/PDSTheme), MIT) goes into the setup after the release, credited in the program and on the site (ruling, 2026-11-28, Phase 2 ledger).
- It is Phase 3, task 3.1; ken owns the UI and the RE, Nanda everything else (ruling, 2026-12-04); 3.1.3 moved to ken (ruling, 2026-12-04); 3.1.1 moved to ken (ruling, 2026-12-04); the themes tab (3.1.2) and saving as a PhoeCord theme (3.1.3) ship with v1.0 (ruling, 2026-12-04).
- It is a port to Rust and egui, not a bundled Python + Qt app.
- Phoenix has no CSS: a theme's values map onto the 2.3.1 token palette; what has no token (blur, background image, custom CSS) is Electron only until 3.1.4 lets Phoenix draw it.

Decisions from Phases 1 and 2 carry forward (GPL-3.0-or-later; every developer does the RE for his own tasks; one task per PR, the whole task; rebase-merge, every commit kept).

**Not doing in Phase 3:** bundling Python, PySide6 or Qt.

## Open questions

1. ~~**UI sounds.**~~ Answered 2026-12-04 (ruling): they come under PDSTheme's MIT licence and ship with the themes tab (3.1.5, 3.1.2).
2. **Phoenix coverage.** Which of blur, background image and custom CSS can Phoenix draw at all? (3.1.4: colours outside the palette and the background picture can; blur cannot, see the ledger)

## Who does what

| | Nanda | ken | ctyzc |
|:---|:---|:---|:---|
| Area | credits and licences | the theme core in Rust (3.1.1, ruling 2026-12-04); the UI and the RE: the themes tab, editors and live preview; saving as a PhoeCord theme and the Phoenix token mapping (3.1.3, ruling 2026-12-04); his own RE in his own Ghidra | USRBG and Decor on the picture URL hook (3.2.7), the site's plugin pages and filters (3.3.1), the site's redesign (3.3.2) and 2.5.1's macOS checks (rulings 2026-12-06); his own RE and `phoecord-recon` since 2026-12-07 |
| Tasks | 3.1.5 | 3.1.1, 3.1.2, 3.1.3, 3.1.4, 3.5.2 | 3.2.7, 3.3.1, 3.3.2, 3.5.1 |

**A PR delivers a whole task**: one PR per task that meets the task's "done when". Nanda merges with **Rebase and merge** after green CI; every PR keeps all its commits.

## Tasks

Details, files and "done when" in [`ai/plan.md`](ai/plan.md). **This table is the only place task status is tracked**; `ROADMAP.md` and `ai/plan.md` carry no checkboxes. Code merged = task closed: a live check never keeps a row open.

### Stage 3.1. PDSTheme in the setup

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **3.1.1** | Theme core in Rust: PDSTheme's CSS generator (`pds/cssgen.py`), the 8 presets, the palette randomizer, `.pds.json` projects read and written, the background image embedded in the CSS | ken | ✅ merged (PR #282, 04.12.2026): `crates/phoecord-installer-gui/src/pds/`. Its CSS matches PDSTheme's byte for byte on the 8 presets and 6 fixtures. |
| **3.1.2** | The setup's themes tab: the six editors (general, typography, colours, background, shapes, effects), the live Discord preview, presets and randomizer buttons, open and save `.pds.json`, custom CSS on top, CSS export | ken | ✅ **closed (2026-12-05, #283)**, for v1.0: the setup's Themes tab with PDSTheme's editors, preview, presets, randomizer, `.pds.json`, CSS export and UI sounds. |
| **3.1.3** | Saving as a PhoeCord theme: CSS for Electron clients (the `phoecord theme` path), the values mapped onto the 2.3.1 token palette for Phoenix, what has no token reported as Electron only | ken | ✅ **closed (2026-12-06, #315)**, for v1.0: "Save to PhoeCord" writes `theme.toml` and the matching CSS. Fonts, shape, scrollbars, animation, custom CSS and solid or gradient backgrounds are Electron only. |
| **3.1.4** | Phoenix RE for what has no token: blur, background image, custom colours outside the palette; hooks or a "cannot" answer per item | ken | ✅ **closed (2026-12-05, #287)**: colours outside the palette (`[remap]`) and the background picture (`[background]`). Blur cannot be drawn (ledger). |
| **3.1.5** | Credits and licences: PDSTheme's MIT notice in `NOTICE` and `LICENSES/`, a line in the setup's Credits section, a `THANKS` entry on the site (en + ru); the UI sounds' licence settled before any ship | Nanda | ✅ **closed (2026-12-04)**, in 0.9.0: PDSTheme's MIT notice, the Credits line and the site's thanks; its UI sounds are MIT too and ship. |

Order: 3.1.1 → 3.1.2 and 3.1.3 (in parallel) → 3.1.5. 3.1.2 and 3.1.3 land before v1.0 (2.4.7 waits on them); 3.1.4 can start any time after v1.0; 3.1.3 lists as Electron only whatever 3.1.4 has not landed.

### Stage 3.2. The plugins after v1.0 (`1.x`)

The 59 plugins marked `1.x` in [`docs/PLUGINS.md`](../PLUGINS.md), until Vencord parity (added 2026-12-04; they had no task before). Grouped by the part of the client they draw on, as Phase 2's 2.3.x tasks are. All of them moved on 2026-12-07; owners and status are in [`docs/phase-2-plugins/`](../phase-2-plugins/README.md). What that table does not list was ported in Phase 2's 2.4.27.

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **3.2.1** | Chat input and messages: AddAttachments, BetterGifPicker, BetterUploadButton, CharacterCounter, CopyEmojiMarkdown, CopyFileContents, DontRoundMyTimestamps, GifPaste, GreetStickerPicker, IrcColors, MentionAvatars, NoMaskedUrlPaste, NoMiddleClickPaste, NoServerEmojis, NoTypingAnimation, PreviewMessage, QuickMention, RevealAllSpoilers, StickerPaste, SuperReactionTweaks | — | ➡️ **moved (2026-12-07)** to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md), P.26–P.45; the ported ones are Phase 2's 2.4.27 |
| **3.2.2** | Media, embeds and links: AlwaysAnimate, BetterGifAltText, BetterYouTubeEmbeds, DirectFileDownload, FixSpotifyEmbeds, HideMedia, ImageFilename, ImageLink, OpenInApp (removed 2026-12-13), ReplaceGoogleSearch, UnlockedAvatarZoom | — | ➡️ **moved (2026-12-07)** to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md), P.46–P.56; the ported ones are Phase 2's 2.4.27 |
| **3.2.3** | Servers, channels, members and friends: RoleColorEverywhere (from 2.3.13, ruling 2026-12-04), AlwaysExpandRoles, BetterRoleDot, ColorSighted, JumpToTop, KeepCurrentChannel, MutedServersActivityBadge, NoOnboardingDelay, NoPendingCount, NoSystemBadge, OnePingPerDM, PermissionFreeWill, PlainFolderIcon, ServerListIndicators, SortFriendRequests | — | ➡️ **moved (2026-12-07)** to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md), P.57–P.68; the ported ones are Phase 2's 2.4.27 |
| **3.2.4** | Account, profiles and activities: AccountPanelServerProfile, BetterActivities | — | ➡️ **moved (2026-12-07)** to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md), P.69–P.70; the ported ones are Phase 2's 2.4.27 |
| **3.2.5** | Voice, calls and sounds: DisableCallIdle, NotificationVolume (removed 2026-12-13, to come back as P.103, 2026-12-18), SecretRingToneEnabler, SoundboardToVoice, StreamerModeOnStream, VoiceChatDoubleClick | — | ➡️ **moved (2026-12-07)** to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md), P.71–P.74; the ported ones are Phase 2's 2.4.27 |
| **3.2.6** | Search, settings and the rest: BetterSearch, BetterSettings, FullSearchContext, LoadingQuotes, NoF1, oneko | — | ➡️ **moved (2026-12-07)** to [`docs/phase-2-plugins/`](../phase-2-plugins/README.md), P.75–P.79; the ported ones are Phase 2's 2.4.27 |
| **3.2.7** | Community pictures: USRBG (banners) and Decor (avatar decorations), served through 2.3.8's picture URL hook; no RE, no `phoecord-recon` (ruling 2026-12-06) | ctyzc | ✅ **closed** (merged 2026-12-07, [#323](https://github.com/Nanda070/phoecord/pull/323), in 0.9.2): `usrbg` and `decor`, off by default, fetching only while their hook is in. |

### Stage 3.3. The site

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **3.3.1** | The site's plugin catalogue: a page per plugin and filters by release and type (ruling 2026-12-06) | ctyzc | ✅ **merged (2026-12-06, #320)**: a page per plugin in English and Russian, with filters by status, release and type. |
| **3.3.2** | The site's full redesign: a new look, colour palette and fonts, motion, a proper mobile version; three steps, each approved by ken: references (5–10 very beautiful, easy-to-use sites), then samples (spec, palette, fonts, mock-ups, motion), then code (rulings 2026-12-06, 2026-12-07); ken advises and approves | ctyzc | ✅ **closed (2026-12-09)**: references and samples (#398), then the site in code (#402), approved by the owner and ken. |

### Stage 3.4. Discord Phoenix on Linux

PhoeCord's on-screen layer on Linux (owner's ruling, 2026-12-11). Phoenix exists on Linux: a community tester (tymon3310, Arch, the official `discord` package) runs **Stable 2.0.101321**, the same build as on Windows: `~/.config/discord/phoenix-2.0.101321/` (also `discordptb`, `discordcanary`, `discorddevelopment`), a 58-byte `Discord` shell script running `bin/discord-phoenix` (ELF x86-64 PIE, dynamically linked, stripped, 397 MB; glibc, libstdc++, X11/xcb and xkbcommon, no OpenSSL), `discord-packaging.json` with `"platform": "linux"`. The network layer worked there from the start; the on-screen layer is in 1.0.0 (3.4.3–3.4.5), through the proxy.

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **3.4.1** | Recon: the Linux Phoenix's manifest and download (`discord_build` for `platform = linux`), install paths and channels, the launcher script and `.desktop` file, early access on Linux, whether it honours `HTTPS_PROXY` and which CA store it trusts (rustls: native certs or bundled roots), X11 vs Wayland | Nanda070/Claude (tymon3310 tests) | ✅ **merged (#559, 2026-12-11)**: the findings are in [`docs/research/phoenix-linux.md`](../research/phoenix-linux.md). |
| **3.4.2** | `phoecord-sigs` reads ELF: sections, `.text`, `.rodata`, relocations; the structural locators run on the Linux binary (`phoecord sigs <ELF>`), the SysV x86-64 calling convention where a locator reads argument registers | Nanda070/Claude | ✅ **merged (#559, 2026-12-11)**: `phoecord sigs` reads the Linux binary and finds every core target (107 of 111 locators on Stable 2.0.101321). |
| **3.4.3** | The loader as a shared object started with `LD_PRELOAD` by `phoecord launch`: its constructor, the hook engine on Linux (inline hooks with `mprotect`), the log, the IPC with the proxy, the in-process or proxy transport | Claude (Nanda's session) | ✅ **merged (#561, 2026-12-11; VM-tested on Arch)**: the loader starts by `LD_PRELOAD` with its hook engine and IPC to the proxy. The hooks themselves are 3.4.4. |
| **3.4.4** | The core hooks on Linux: gateway, settings section and pages, menus, profiles, theme; then the on-screen plugins, as on Windows | Claude (Nanda's session) | ✅ **merged (#566, 2026-12-12; VM-tested on Arch, proxy transport)**, in 1.0.0: the core hooks and the plugins' surfaces. Not in it: CharacterCounter's reader, streamer mode's automatic switch, the owner crown, the in-process transport (3.4.6). |
| **3.4.5** | Installer and app: discover the Linux Phoenix, a "Discord Phoenix (PhoeCord)" `.desktop` entry, the app's tile, the `.deb`/`.rpm`/tarball ship the loader | Claude (Nanda's session) | ✅ **merged (#560, 2026-12-11; VM-tested on Arch)**: discovery, `phoecord phoenix install`, `.desktop` entries, and the packages ship the loader. |
| **3.4.6** | The in-process transport on Linux: the network detours with System V entries, so `auto` can pick the in-process transport and the early hooks work there; the proxy stays as the fallback. Linux only: Windows is untouched | Claude (Nanda's session) | ⏸️ deferred (owner, 2026-12-12), not started: the proxy already carries the UI layer and the plugins on Linux. |

## Risks

- **A port, not a copy.** About 1,500 lines of CSS generator plus QML editors are rewritten; the output must match PDSTheme's for the same project, or `.pds.json` files from PDSTheme will look different.
- **Vencord CSS drift.** PDSTheme targets Vencord / Vesktop class names; Discord changes them, and the CSS breaks on Electron clients.
- **Phoenix has no CSS.** Some of a theme may never reach Phoenix; the user must see which parts are Electron only.
- **Licences.** PDSTheme is MIT, compatible with GPL-3.0-or-later with its notice kept; its UI sounds come under the same MIT licence (its README carves out only the font; ruling 2026-12-04), kept in `crates/phoecord-installer-gui/assets/sounds/pdstheme/`; its JetBrains Mono Nerd Font is OFL-1.1 (the setup already has its own font).

## Living docs and publications

- [`docs/CHANGELOG.md`](../CHANGELOG.md): an "Unreleased" line in every PR.
- [`docs/CODE_MAP.md`](../CODE_MAP.md): every new file, config key and env variable.
- [`ARCHITECTURE.md`](../ARCHITECTURE.md): if the theme format or the theme engine changes.
- `NOTICE`, `LICENSES/`, `site/src/lib/credits.ts`: 3.1.5.

## How to start

Read [`AGENTS.md`](AGENTS.md), then [`ai/spec.md`](ai/spec.md) and your task in [`ai/plan.md`](ai/plan.md). Branch from a fresh `main`.

### Stage 3.5. New Discord builds

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **3.5.1** | macOS Canary 2.0.102215: the 37 locators it lost against Stable 2.0.102170 (PhoeCord's settings pages, the GIF picker, pictures, emoji and GIF animation, the friend and message counts, the access check) | ctyzc | open |
| **3.5.2** | Windows Canary 2.0.102215: the two locators it lost, 335 of 337 ([#1304](https://github.com/Nanda070/phoecord/issues/1304)): ColorSighted's status marks (`status_shape`) and PinDMs' sync of the DM list (`dm_list_sync`) | ken | ✅ closed (2026-12-25) |

## Where things are

| What | Where |
|:--|:--|
| Installer GUI (the setup) | `crates/phoecord-installer-gui/src/` |
| Setup tabs | `crates/phoecord-installer-gui/src/tabs/` |
| Setup Credits section | `crates/phoecord-installer-gui/src/tabs/settings.rs` |
| Theme engine (Phoenix) | `crates/phoecord-loader/src/theme/` |
| Theme tokens | `crates/phoecord-loader/src/theme/tokens.rs` |
| Built-in themes | `themes/` |
| Site credits | `site/src/lib/credits.ts` |
| Upstream | [github.com/PrikolProvider/PDSTheme](https://github.com/PrikolProvider/PDSTheme) |
