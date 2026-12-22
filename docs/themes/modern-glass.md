# Modern Glass: what matches, what differs and what can't be done

PhoeCord's built-in Modern Glass (`themes/modern-glass.toml`, and `themes/modern-glass-light.toml` for Discord's Light appearance) is inspired by **[Alexis Modern](https://github.com/AlexisJonsson/AlexisJonsson.github.io/tree/master/BetterDiscordAddons/Themes) by AlexisJonsson** and its **[Revamped version by hxntxihero](https://github.com/hxntxihero/Alexis-Modern-Theme-Revamped)** (the beta of 2026-12-06). The look and the idea are theirs. Neither has a licence, so nothing of them is copied (no CSS, icons or pictures): both files are PhoeCord's own, written for Phoenix after the look. "Modern Glass" is a working name.

**Nothing here was tried on a running client yet.** The selectors name element IDs recorded on Windows Stable 2.0.101989; a test (`crates/phoecord-loader/src/theme/modern_glass_elements.rs`) holds every one to those paths, and the two versions' rules to each other.

## Matches

| Alexis Modern Revamped | Here |
|:---|:---|
| One flat base (`#1f1f1f`; light `#f2f3f5`) under the top bar, channel list, header row and member list, no lines between them | the same colours in `[colors]`; the containers' own fills, borders and Phoenix's frame line taken away |
| The chat a card one step off the base (`#2b2b2b`; light white), 12px round top corners | `#chat-pane`; a forum and the friends list too |
| Near-white accent `#ececf1` with ink `#141416` (light: `#1c1c21`, `#f5f5f7`) on switches, radios, boxes, main buttons, sliders, reactions, mentions; links stay blue | `[colors]` |
| Discord's blurple gone from Home, tags and badges | a plain grey, white on it |
| Message box: a pill (22px corners, `#414141`), 12px from the sides and the bottom, round button wells, no apps button | `#composer-area`; delete the `#apps` rule for the button |
| Inbox as a round well; page title, back / forward and help hidden | `#inbox`; delete a selector of the "Title bar" rule to have one back |
| Search fields as pills; quiet row washes with 8px corners; thin scrollbars; pill reactions; round embeds and pictures; no amber on mentioned messages | element rules and `[colors]` |
| Clean member and DM lists: no lines, name plate pictures hidden | `#member-list-aside`, `#member`, `#dm-plate` |
| Menus with 14px corners, a hairline and rounded items; tooltips as small chips with no arrow; rounder dialogs; settings with the page list on the base and the page as the card | element rules and `[colors]` |
| Divider after Home, 10px between servers | Phoenix's own divider; `--mg-server-gap` |
| Segoe UI for text | where it is installed (Windows); no font is shipped |

## Differs

| Original | Here | Why |
|:---|:---|:---|
| Horizontal server bar | the server list stays on the left, in the same style | see "The horizontal server bar" |
| 50px server icons (Discord's are 40px) | Discord's size | Phoenix draws each icon on its own mask (`BlobMask`), which carries its size and its layers' sizes as numbers, not as layout: a rule can enlarge the box around it, not the drawing |
| Account button at the right of the top bar | your name and avatar stay in the dock | they are a child of the user panel at the window's bottom; a rule cannot give an element another parent, and stretching the panel over the window would put it over the lists and break the room Phoenix keeps for it |
| Dock of three round buttons, centred; voice panel and Spotify as cards above it, corners tightened where they meet | the whole user panel is one floating card with one hairline; the voice panel is part of it. The SpotifyControls card keeps its own look above it | the voice panel's and the card's containers have no recorded ID, and a rule cannot tell which of them are showing |
| Frosted glass (`blur-mode: full`) | solid surfaces, as the original's `blur-mode: off` | see "Cannot" |
| Server banner as a card under the server's name | the same in the dark version, by padding inside Phoenix's box, so smaller; the light version keeps Discord's banner | Discord keeps the name over a banner white, which needs the picture behind it |
| White mark beside the open channel, server and member | Discord's own marks | rules have no selected state |
| Messages scroll on under the message box and the header | they end above it, as in Discord | without blur the text would run through them |
| Muted text `#787878` | `#96969c` | about 3:1 on the chat card is hard to read |

## Cannot, by element rules

| Original | Why |
|:---|:---|
| Backdrop blur | Phoenix has no blur behind an element, and nothing in PhoeCord adds one (`[background]` bakes blur into its own picture's file) |
| Shadows, sheens and fades, profile colour wash, ambient banner | no gradients or shadows in rules |
| Animations (menu cascade, springs, member list slide) | no transitions or transforms |
| Menu presets and menu icons, Cut / Copy / Paste as a row | entries have one shared ID (`el`), and icons need new elements |
| Small-caps category and group labels, bigger member names, times shown on hover | text sizes and case are the text's own; no hover through a parent |
| Offline members greyed, chevrons of the dock's buttons shown on hover | no state in rules, no hover through a parent |
| Gift button | not in the recording, so no rule; HideNitroClutter hides it |
| Profile popouts, emoji picker, call view, soundboard | no recorded IDs yet; they take the palette |
| Rounded window corners | the window is Windows' |

### The horizontal server bar

The rules can move and size the list's container (`#rail-nav` as a strip under the title bar), and re-place each row's pill. They cannot turn the list. `#rail-list` is not a flex box but Discord's own virtual list (`mana_gpui::components::virtual_list`): each frame it lays its rows out one by one, each as a layout of its own, and puts row *n* at the sum of the heights before it. `flex-direction` has nothing to act on, a row's own position is not read by the list, and a selector cannot count rows (each is a first child), so no rule can place them side by side. A list squeezed into a strip would show one server.

What the engine would need (not built; the owner decides):

1. A detour on the virtual list's prepaint for the list whose ID is `rail-list`: rows placed along x, the visible range taken from the width, row widths as the pitch.
2. Its wheel and scroll-to handling fed with the wheel's y as x (`smooth_wheel.rs`), and the "new above / below" jumps.
3. The server list's drag and drop (`rail.rs`), which finds the slot from the pointer's y.
4. Tooltips opened below instead of to the right, and the open folder's tray drawn along x.
5. The room of the column: Phoenix takes the list's 64px and the user panel's height off it.

Rules would do the rest: the strip's place, the pills, the base. A detour on the `BlobMask`'s size would give 50px icons, and an account button drawn by PhoeCord's overlay (opening Discord's own popout) the one at the right.

## Settings

In a copy of the theme file (Themes folder):

| Original | Here |
|:---|:---|
| `--hxh-accent`, `--hxh-accent-ink` and their light pair | `[colors]`: replace `#ececf1` and `#141416` (light: `#1c1c21`, `#f5f5f7`) |
| `--hxh-safe-zone` | `--mg-safe-zone` (12px) |
| `--server-spacing` | `--mg-server-gap` (10px) |
| `--hxh-banner: card / native` | the four `--mg-banner-*` (all `0`: Discord's banner) |
| `--hxh-apps-button` | delete the `#apps` rule |
| `--hxh-blur-mode` | always as `off` |
| corners (fixed in the original) | `--mg-card-radius`, `--mg-message-box-radius`, `--mg-dock-radius`, `--mg-menu-radius`, `--mg-row-radius` |
| bar tint, header gap, icon size, account button, divider, category alignment, voice hover, dock stack, typing dots, sticker corners, member list animation, menu presets | none: what they set is not here (above) |

The light version is a theme of its own, because PhoeCord does not read Discord's Light / Dark switch: pick it with Discord on Light, the other with Discord on Dark. A Nitro colour theme paints over both.

## Live check

Windows, Stable, Discord on Dark, at 80%, 100% and 125% zoom:

1. **Apply** "Modern Glass" on the Themes page. `loader.log` has no `element rules: off` and no `@font-face` line; text is in Segoe UI.
2. **Top bar**: one colour with the server list, channel list and header, no lines; the inbox opens; window buttons, PhoeCord's title buttons and toolbox work.
3. **Server list**: icons centred, 10px apart, none cut; Home's logo visible at rest, hovered and open; wheel scrolling, dragging a server, opening a folder, pills and tooltips work; the last server is reachable.
4. **Channel list**: a server with a banner shows it as a card under the name, also while scrolling the list; without one nothing is shifted; hovered and open rows rounded; the width handle works; the last channel clears the dock.
5. **Dock**: one card, unbroken hairline, over a name plate too; mute, deafen and settings work; the same in a call (voice panel, CallTimer), with the SpotifyControls card and with PhoeCord's panel buttons.
6. **Chat**: round top corners, no square corner of another colour behind them; the new-messages pill; a mention, an embed, a picture, a hidden spoiler (its text not visible), reactions.
7. **Message box**: a pill with 12px around it and nothing square behind it; the same with a reply bar, an attached file, several lines and the `@` list open; PhoeCord's chat bar buttons and character counter in place; a thread's box too.
8. **Header**: search field a pill, also in a DM and a thread; its results open.
9. **Member list**: no line, no name plate pictures; the activity line under a name still shown.
10. **Friends**, a **forum**, a **thread beside the chat**: each a card on the base.
11. **Menus** (message, server, channel, reactions; over a dialog too): 14px corners, one hairline, items rounded, PhoeCord's entries work. **Tooltips**: chip, no arrow.
12. **Buttons and switches** in a dialog and in Settings: main button near-white with dark text, switches near-white with a dark knob.
13. MessageLogger's deleted messages and PhoeCord's notifications look as before.
14. Discord on Light, "Modern Glass Light": steps 2 to 12, all text readable.
15. Back to another theme: everything returns.

macOS and Linux: `::before`, `::after` and `@font-face` need element builders PhoeCord does not locate there yet, so the dock has no hairline; the rest applies.
