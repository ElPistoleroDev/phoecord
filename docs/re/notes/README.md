# Reverse-engineering notes on Discord Phoenix

The working notes of PhoeCord's reverse engineering of Discord's Phoenix desktop client that the code refers to, published so that plugin and theme authors can see how the client is built: GPUI views, elements, styles, events, the HTTP and gateway paths, and how PhoeCord finds each of them.

Read them with care:

- **Each note is about one build.** Addresses (RVAs) and struct offsets are for the build the note names (mostly 0.1.0.2208 and 0.1.0.2498, Development builds PhoeCord no longer supports). PhoeCord never hard-codes them: the loader finds every target structurally on each build (`crates/phoecord-sigs`). Use a note for the idea and the shape, then find the target again on the build in front of you (`phoecord sigs <exe>`).
- **They are notes, not documentation.** Some conclusions were later revised; the code and [`ARCHITECTURE.md`](../../ARCHITECTURE.md) win where they disagree. Open questions are marked as such.
- **Kept out:** disassembly and decompiler listings (Discord's code), raw dumps and logs, and personal data (account and server ids are replaced by `<id>`).
- Plugins never need these addresses: they work through the Plugin API ([`docs/PLUGINS.md`](../../PLUGINS.md), `wit/`).

| Note | What it is about |
|:---|:---|
| [`ken-static-2.3.3-2026-11-28.md`](ken-static-2.3.3-2026-11-28.md) | 2.3.3: the settings page value, static (ken, 2026-11-28) |
| [`ken-static-2.3.3-switch-row-2026-11-30.md`](ken-static-2.3.3-switch-row-2026-11-30.md) | 2.3.3: the switch row as an element, its click and a plain label (static, 2026-11-30) |
| [`ken-static-2.4.11-edit-last-2026-12-03.md`](ken-static-2.4.11-edit-last-2026-12-03.md) | ken, static, 2.4.11 — MessageLogger client patches: first leads (2026-12-03) |
| [`ken-static-2.4.12-image-2026-12-03.md`](ken-static-2.4.12-image-2026-12-03.md) | 2.4.12 safe image element — static pass (ken, 2026-12-03, Phoenix 0.1.0.2208) |
| [`ken-static-2.4.9-frames-2026-12-02.md`](ken-static-2.4.9-frames-2026-12-02.md) | 2.4.9: asking Phoenix for one more frame (ken, static, 0.1.0.2208) |
| [`re-2-3-10-render-abi-2026-11-29.md`](re-2-3-10-render-abi-2026-11-29.md) | View render ABI and adding an element (2.3.10, 2.3.4, 2.3.14, 2.3.21; static, 2026-11-29) |
| [`re-2-3-15-chat-bar-2026-12-05.md`](re-2-3-15-chat-bar-2026-12-05.md) | 2.3.15 chat input: live run 1 (2026-12-05) |
| [`re-2-3-18-viewer-2498-2026-12-08.md`](re-2-3-18-viewer-2498-2026-12-08.md) | 2.3.18 on Phoenix 0.1.0.2498: the media viewer and the video view, live (jinjer, 2026-12-08) |
| [`re-2-3-19-list-ids-2026-12-05.md`](re-2-3-19-list-ids-2026-12-05.md) | 2.3.19: where the list views keep their ids (meeeooooowwwwwww, 2026-12-05) |
| [`re-2-3-4-style-and-hover-2026-11-30.md`](re-2-3-4-style-and-hover-2026-11-30.md) | Style fields and group hover on a Div (2.3.4; static, 2026-11-30) |
| [`re-2-4-15-theme-plugins-2026-12-07.md`](re-2-4-15-theme-plugins-2026-12-07.md) | 2.4.15: ClientTheme, FixCodeblockGap, NoMosaic (Phoenix 0.1.0.2208) |
| [`re-2-4-18-click-event-2026-12-06.md`](re-2-4-18-click-event-2026-12-06.md) | 2.4.18: the click event and Backspace (RE, 2026-12-06) |
| [`re-2-4-21-leftovers-2026-12-06.md`](re-2-4-21-leftovers-2026-12-06.md) | 2.4.21 on Phoenix 0.1.0.2498: leftovers (2026-12-06) |
| [`re-navigation-2026-12-22.md`](re-navigation-2026-12-22.md) | Going to a channel or a message: the client's own link hand-off (static, Stable 2.0.101989 and Canary 2.0.102113, 2026-12-22) |
