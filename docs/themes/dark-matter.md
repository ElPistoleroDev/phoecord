# Dark Matter: what is 1:1 and what differs

PhoeCord's built-in Dark Matter (`themes/dark-matter.toml`, since 1.6.0) ports **Dark Matter 3.0.0** by Tropical (Tropix126), a remake of the theme by Hammock (cosmicsalad), MIT ([github.com/DiscordStyles/DarkMatter](https://github.com/DiscordStyles/DarkMatter), commit `3fe701e7`). `[colors]` is its variables as palette tokens, `[elements]` its panels as [element rules](../element-rules.md), written by hand from `DarkMatter.theme.css` and `src/base.css`. The licence is `LICENSES/MIT-dark-matter.txt`.

Needs Discord's Dark appearance. Run live on Windows, Stable 2.0.102170, on 2026-12-25.

## No picture

The original shows a picture of blue smoke (`i.imgur.com/7SbtKvw.png`, titled only "Abstract Smudge Wallpaper") and a moving picture on the DMs button. Neither names its author or a licence, in the theme or where it is hosted, so PhoeCord does not use them. The panels lie on the theme's own solid colour, `#161921`.

To put your own picture, edit the theme file: uncomment the two lines under "Your picture", name an `https` link or a file, and change `--window` from `#161921` to `#000000cc`. PhoeCord then keeps your copy and does not update it.

## The same

| Dark Matter | Here |
|:---|:---|
| `--background-solid` `#161921`, `-dark` `#101218`, `-darker` `#0c0e12` | the window and popouts; the channel and member lists; the account panel and dialogs' feet (`--rail`, `--list`, `--members` are black over the first) |
| `--accent` `#25ace8` | mentions, focus, sliders, the mark of an unread or open server |
| `--accent-alt` `#1d6586` | buttons, switches, tooltips, scrollbars, the new-messages bar |
| Rows darker under the pointer (black 30%) and when open (black 60%) | `interactive-background-*` |
| Message box with no fill and a 2px ring, corners 5px; messages' corners 4px | `#composer-area`, `#msg` |

## Different, and why

| Dark Matter | Here | Why |
|:---|:---|:---|
| Channel names white at 30%, icons at 50% | 58% | at least 4.5:1 |
| Text white at 60%, quiet text `#8a8e94` | 65%, `#abafb5` | the same, also over a bright picture of your own |
| Each panel black at its own alpha over the picture | lighter shades over the solid colour | without a picture they would all be black |
| Links `#25ace8`; code on white at 10% | links `#3db5eb`; code on black at 35% | the same |
| Karla (Google Fonts) | Discord's font | Karla has no Cyrillic; the FontChanger plugin sets a font |
| Account panel across the server and channel lists, "Discord" in the title bar, smaller window buttons, 40px server icons, higher headers | Phoenix's own | moving these parts needs live checks |
