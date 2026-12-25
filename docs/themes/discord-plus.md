# Discord+: what is 1:1 and what differs

PhoeCord's built-in Discord+ (`themes/discord-plus.toml`, since 1.6.0) ports **Discord+ 3.4.1** by PlusInsta (Paulo Ødegård), MIT ([github.com/PlusInsta/discord-plus](https://github.com/PlusInsta/discord-plus), commit `8a5628ff`). `[background]` is its picture, `[colors]` its settings as palette tokens, `[elements]` its panels as [element rules](../element-rules.md), written by hand from `DiscordPlus.theme.css` and `src/DiscordPlus-source.theme.css`. The licence is `LICENSES/MIT-discord-plus.txt`.

Needs Discord's Dark appearance; the theme's light half is not ported. Run live on Windows, Stable 2.0.102170, on 2026-12-25.

## The picture

"Moonlit Dusk" (2018) is the theme author's own drawing: the file they publish as the theme's default (`i.ibb.co/1yMXFFr/Moonlit-Dusk-2018.webp`) names PlusInsta as its creator and gives that title. No licence is written for the picture by itself. PhoeCord does not ship it: the theme links to it, as the original does. The link is the smaller copy the original's stylesheet names (`i.imgur.com/3AiL3yN.png`, 4000 x 3000), because the newer one is 8000 x 6000, about 190 MB once decoded. Imgur sees the request, and where Imgur is not reachable no picture shows. Change it in the theme file, or delete `[background]` for none.

## The same

| Discord+ | Here |
|:---|:---|
| `--dplus-bgc-ui-base` hsl(320, 50%, 2.5%) at 80% | title bar, server list, channel list, header, member list |
| `--dplus-bgc-chatmsg` hsl(320, 50%, 10%) at 88% | the chat |
| Accent hsl(320, 60%, 31%), darker under the pointer | buttons, switches, badges, the new-messages bar, scrollbars |
| Links at hue 197 | `text-link` |
| `--dplus-spacing-app` 10px, `--dplus-radius-ui` 10px | the gaps between the panels and their corners |
| `--dplus-radius-server` 20% | server icons' corners 8px |

## Different, and why

| Discord+ | Here | Why |
|:---|:---|:---|
| Each group of messages a card of its own | the chat one card | rules cannot tell where a group of messages starts |
| Panels 10px from the window's edges and the title bar | title bar and server list at the window's edge, the header right under the title bar | Phoenix's window buttons and its account panel stay where they are |
| Avatars as rounded squares, 64px in the chat | Discord's | they have no ID to name |
| Blur behind panels and popouts at 80% | no blur; popouts and the account panel nearly solid | Phoenix cannot blur |
| Poppins, Roboto, Righteous | Discord's font | Poppins and Righteous have no Cyrillic; the FontChanger plugin sets a font |
