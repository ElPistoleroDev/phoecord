# Phase 5. PhoeCord on Android: the trial

Does PhoeCord's code run inside Discord Phoenix on Android, and is it worth making a real PhoeCord Mobile? I opened it on 25.12.2026, beside Phase 4.

> The rulings are in [`ai/ledger.md`](ai/ledger.md). How to work, and the reverse-engineering rules: [`../phase-3/AGENTS.md`](../phase-3/AGENTS.md).

## Status

25.12.2026: **17 tasks, 9 closed.** 5.1.1 and 5.1.2 are answered; 5.1.3 (loader, patcher) and 5.2.1 (the shared code for Android) are built. 26.12.2026: **it works in an emulator.** Inside Phoenix 359.24 (Android 15, arm64, on an Apple Silicon Mac) the loader starts, the hooks are in, NoTrack answers `/science` and MessageLogger keeps deleted messages. What only a phone can tell is left of 5.1.4. **The trial ended with a yes**: stage 5.4 is the way to a version for users.

## Decisions

- Same repository, own crates and own branches. Code shared with the desktop is changed only after asking me, and nothing of Phase 5 goes into 1.6.0.
- Android only (arm64, Android 9 or later). iOS is not part of the trial.
- No ready Discord APK in our releases or anywhere else of ours: the user's own copy is patched on the user's side.
- The trial can end with "no". Stage 5.2 starts only when 5.1.2 finds enough functions.
- An emulator on a PC is good for a first look only: it translates ARM code, so what our hooks do there proves nothing about a phone. On a Mac with Apple Silicon the emulator runs ARM code directly, so there the hooks can be tried too; the last word is still a phone's.

## What is known

- The app's layout, the bridge and how to get in: [`ai/android-facts.md`](ai/android-facts.md), checked against build 361205 in [`ai/android-361205.md`](ai/android-361205.md).
- What on-screen plugins need, the recorder that finds it out, and which plugins are worth bringing: [`ai/android-screens.md`](ai/android-screens.md).
- ClientTheme on Android, which colours it changes and which not: [`ai/android-colors.md`](ai/android-colors.md).
- PhoeCord's badges on profiles: how they come without drawing, what is not known, the steps for the emulator: [`ai/android-badges.md`](ai/android-badges.md).
- Building the Phase 5 crates on Windows: [`ai/android-build-windows.md`](ai/android-build-windows.md).
- Requests and the gateway pass through a bridge between Rust and Java. NoTrack needs no address in Discord's library; MessageLogger is better served by the table of gateway events inside it. Read from the code, not run yet.

- The interface of Phoenix on phones is the system's own, not GPUI. The logic in Rust is shared with the desktop.
- By the layers in [`../PLUGINS.md`](../PLUGINS.md): 39 network plugins could move almost as they are, 45 only in their network part, 98 on-screen ones would have to be written anew. This is an estimate from the code; the trial tells.

## Tasks

**This table is the only place task status is tracked.** Code merged = task closed; a task that only finds something out is closed when its answer is written down.

### Stage 5.1. Does it work at all

In this order: each task needs the one before it.

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **5.1.1** | Discord's Android app taken apart: which library holds Phoenix, for which processors, how it is loaded, how the interface talks to it; the version written down | ken | ✅ [`ai/android-361205.md`](ai/android-361205.md) |
| **5.1.2** | The way for the network plugins. First the bridge between Rust and Java: do requests and the gateway pass through it, can they be read and changed there. Only if not: our locators for the gateway and the requests on that library. The answer: go on or stop | ken | ✅ go on: [`ai/android-361205.md`](ai/android-361205.md) |
| **5.1.3** | The loader for Android: our library starts inside Discord and writes a log; a program that patches the user's own APK and signs it with all its splits | ken | ✅ closed (2026-12-25): `phoecord-loader-android`, `phoecord-android-patcher` |
| **5.1.4** | The first start on a real phone: install over USB, start, logs back to ken. In an emulator with a Nitro account it all works: [`ai/android-359024-live.md`](ai/android-359024-live.md). On matvee's phone (Galaxy S24+, Discord 359.20) the patched app installs, starts and signs in; Phoenix did not start without Nitro, so the loader is not checked on a phone yet ([#1351](https://github.com/Nanda070/phoecord/issues/1351)) | matvee; the last step: Nanda, on his own phone | open |
| **5.1.5** | Phoenix without Nitro: the patcher makes the app choose Phoenix by itself, as the desktop loader already takes its access gate away. First by hand: is the switch `launch_client` = `phoenix` enough, does the old client set it back, is there a second check inside Phoenix or on the server | ken | open, after 5.1.4 |

### Stage 5.2. First plugins

Split among people after 5.1.

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **5.2.1** | The shared code (Plugin API, network plugins) builds for Android without the desktop's interface | ken | ✅ closed (2026-12-25): [`ai/android-361205.md`](ai/android-361205.md) |
| **5.2.2** | Three to five plugins, first NoTrack and MessageLogger | ken | ✅ closed (2026-12-26): both work in the emulator, [`ai/android-359024-live.md`](ai/android-359024-live.md) |
| **5.2.3** | The simplest way to switch plugins on and off on the phone: `/phoecord plugins` and `/phoecord toggle` in any chat, as on the desktop; after two starts in a row that crashed, the plugins go off by themselves | Nanda | ✅ closed (2026-12-26), works in the emulator: [`ai/android-359024-live.md`](ai/android-359024-live.md) |

### Stage 5.3. The decision

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **5.3.1** | PhoeCord Mobile or not: what worked, what the upkeep costs, what users asked for in the poll | Nanda | ✅ yes (2026-12-26): PhoeCord supports Android, stage 5.4 |

### Stage 5.4. PhoeCord for Android

From the trial to something a user can install.

| Task | What | Who | Status |
|:--|:--|:--|:--|
| **5.4.1** | PhoeCord's page inside Discord's own settings, with a switch for each plugin and its options. `/phoecord` stays as the way in when the page breaks | Nanda | ✅ closed (2026-12-26): the page and the switches (#1382), the options (#1391); both work in the emulator |
| **5.4.2** | The network plugins: which of the 39 work over the bridge as they are, switched on in groups, each group tried live. First what they lack here: requests of our own to Discord and frames to the gateway | Nanda | in work: 33 plugins can be switched on. The first 24 ran together in the emulator for half an hour without a crash (#1385, #1391). Of the 7 that ask Discord or another site first (#1404), Dearrow works in the emulator, BetterSearch does not see Android's search, the others are being tried. KeywordNotify and RelationshipNotifier with Android's notifications are in (#1407), not tried live. Frames to the gateway are open |
| **5.4.3** | What on-screen plugins need: message menu, profile, message box, colours. Then a list of the plugins worth writing anew | free | open |
| **5.4.4** | Installing without a command line: the user's own Discord is patched, signed and installed on the user's side, and updated without signing in again | Nanda; the check on a real phone: matvee | in work: the patcher signs by itself, without the Android SDK and Java (#1380); the installer page (#1386, #1399) installed and updated Discord on matvee's phone through an ADB server; Samsung phones over USB alone are #1415. The last fixes wait for a live check |
| **5.4.5** | CI builds the Android loader and patcher and runs their checks, so that desktop work cannot break them unseen | Nanda | ✅ closed (2026-12-26): the job "Android loader" in `ci.yml` |
| **5.4.6** | A new Discord build on Android: how we notice it, what is checked, what a user sees when we do not know the build yet | matvee | open |
| **5.4.7** | The guide, the FAQ and the site in three languages, and the first release with Android in it | Nanda, last | open |
| **5.4.8** | Installing without a computer: a page of phoecord.dev, opened on the phone, patches Discord in the browser and gives back one APK, beside the normal Discord or instead of it. Everybody has a signing key of their own, and Discord's signature is checked before patching | Nanda | in work |
