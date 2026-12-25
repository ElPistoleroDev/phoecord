# NotAnotherAnimeTheme: what is 1:1 and what differs

PhoeCord's built-in NotAnotherAnimeTheme (`themes/not-another-anime-theme.toml`, since 1.6.0) ports **NotAnotherAnimeTheme 3.2** by puckzxz ([github.com/puckzxz/NotAnotherAnimeTheme](https://github.com/puckzxz/NotAnotherAnimeTheme), commit `8d834a2a`), which its author released into the public domain (the Unlicense: no notice is required; `NOTICE` names the theme all the same). `[colors]` is its variables as palette tokens, `[elements]` its panels as [element rules](../element-rules.md), written by hand from `NotAnotherAnimeTheme.theme.css` and `css/v3/naat.v3.css`.

Needs Discord's Dark appearance. Run live on Windows, Stable 2.0.102170, on 2026-12-25.

## No picture

The original's background (`i.imgur.com/j1Z6HVc.jpg`) and its DMs button (`i.imgur.com/63g6Em8.jpg`) are anime drawings whose artists the theme does not name. The Unlicense gives away only what is the author's own, so PhoeCord does not use them. The theme is made for a picture, so putting your own is worth it: edit the theme file, uncomment the two lines under "Your picture", name an `https` link or a file, and change `--window` from `#121417` to `#000000cc` (the original's `--theme-transparency`). PhoeCord then keeps your copy and does not update it.

## The same

| NotAnotherAnimeTheme | Here |
|:---|:---|
| One shade over the whole window, no panel with a colour or a line of its own | `#workspace`; every panel cleared |
| Account panel and message box black at 60% | `--box`, `chat-input-background` |
| Embeds and code black at 60%, reactions with no fill | `embed-background`, `background-code`, `reaction-*` |
| `--main-theme-color` `#43b581`; hover `#3cca8a` | buttons, switches, focus, the mark of an unread or open server |
| Mentions amber: 5%, 8% under the pointer, a full bar | `message-mentioned-*`, `icon-feedback-warning` |
| Folder `#2f3136`, scrollbar grey at 20% | `guild-folder-background`, `scrollbar-*` |

## Different, and why

| NotAnotherAnimeTheme | Here | Why |
|:---|:---|:---|
| Channel names `#8e9297` | `#b4b7bb` | at least 4.5:1, also over a bright picture |
| White on the green and on the new-messages bar `#7289da` | dark text on the green; the bar `#5a6fb8` | the same |
| Menus at 80% with blur | nearly solid | Phoenix cannot blur |
| Two to four columns of servers | one | element rules cannot wrap Phoenix's server list |
| A turning rainbow ring round unread servers | the mark at the left, in the green | no animations in element rules |
| Pictures in the user popouts | none | one picture, behind the whole client |
