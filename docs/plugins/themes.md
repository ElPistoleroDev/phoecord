# Themes

A PhoeCord theme is a small TOML file with a name and a palette. The Phoenix loader reads it and
paints the client with it (task 2.3.1); while you edit the file, the client follows within two
seconds.

> **Status.** The format, the colour parser, the file watcher, the built-in themes, the
> hook that writes a theme into Phoenix's palette and the element rules (below) are written; the
> palette hook runs on Windows, Linux and, since #887, macOS (Apple Silicon). The element rules
> run on the supported Windows builds; on Linux and macOS a few of them (made hover styles, `::before`
> and `::after`, `@font-face` files) do nothing yet, see [`element-rules.md`](../element-rules.md).
> Discord's own colour theme (a Nitro gradient theme such as Midnight Blurple) paints over a
> PhoeCord theme: use Discord's Dark or Light (Settings, Appearance); PhoeCord's Themes page says
> so when it sees one on.

## The file

Put it as `theme.toml` next to `config.toml`. It is read when the client starts and
again whenever it changes. A file that cannot be read as TOML changes nothing and is reported in
the loader log; once it is mended it applies.

```toml
name = "Midnight"

[colors]
background-base-low = "#101014"
background-base-lower = "rgb(20, 20, 26)"
text-default = "hsl(0, 0%, 93%)"
text-muted = "#9a9aa6cc"     # with alpha
background-brand = "#8c9eff"
```

- `name`: shown in the themes picker. Without it, the file name is used.
- `author`: who made it; shown before a theme from a link is installed.
- `[remap]` (Windows only) and `[background]` (Windows, Linux and macOS): see below (task 3.1.4).
- `[elements]`: CSS rules that style the client's elements, see below.
- `[colors]`: Phoenix palette token → colour. The keys are Phoenix's own 749 design-token names
  (`background-brand`, `text-default`, `border-subtle`, …; the full list is
  [`tokens_data.txt`](../../crates/phoecord-loader/src/theme/tokens_data.txt)). A key that is not
  one of them is skipped and reported in the loader log; the rest of the file still applies.
- Colours: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()` / `rgba()`, `hsl()` / `hsla()`, and, as Midnight writes them, `oklch()`, `color-mix()` (in `srgb`, `hsl` or `oklch`) and `transparent` (`theme/css_color.rs`).
- A bad entry (unknown shape, a colour that does not parse) is skipped and reported; the rest of
  the theme still loads.
- The first time the client reads its palette, the loader log gets one `theme: first call:` line
  with the palette's tag and the first 24 default colours by token name.

The tokens the built-in themes set (the three `background-base-*` rows are checked on 2.0.101321;
the built-in themes also set the chat input, hover/selected row and panel tokens, guessed from
Discord's own variable names):

| Token | What it paints |
|:---|:---|
| `background-base-low` | Not seen painting anything on 2.0.101321 (set anyway) |
| `background-base-lower` | The chat and the member list (confirmed on 2.0.101321) |
| `background-base-lowest` | The server rail, channel list, title bar and chat header (confirmed on 2.0.101321) |
| `background-surface-high` | Menus, popouts, tooltips |
| `text-default` | Normal text |
| `text-muted` | Secondary text, timestamps |
| `text-link` | Links |
| `background-brand` | Buttons and accents |
| `status-online`, `status-warning`, `status-danger` | Status colours |

## Colours outside the palette

`[remap]` draws one colour as another wherever the client builds it: colours written in the
client's own code that no token holds, and palette colours alike (task 3.1.4).

```toml
[remap]
"#1a1a1e" = "#101014"        # this colour at any alpha; its alpha is kept
"#5865f266" = "#ff007766"    # exactly this colour, alpha included
"#2b2c31" = "#20202880"      # this colour at any alpha, drawn at alpha 0x80
```

- Keys and values are hex only: `#rgb`, `#rrggbb` (any alpha matches, and a value of this form
  keeps it), `#rgba`, `#rrggbbaa` (exact). An exact key wins over a key without alpha.
- A remap of a value the palette also holds changes that token too.
- At most 256 entries; a bad entry is skipped and reported as `remap.<key>`.
- Applies from the client's start and on every edit of the file.

## Background picture

```toml
[background]
image = "midnight.png"   # next to theme.toml or in the themes folder, or an absolute path
# image = "https://example.com/picture.jpg"   # or an https link
fit = "cover"            # optional: "cover" (default) fills the window, "contain" shows it whole
effect = "waves"         # optional, Windows: "gradient", "waves", "stars" or "aurora" instead of the picture
```

An `https` link is loaded by the client's own image element, the way it loads avatars and
banners (no loopback server; the picture's host sees the request).

The loader draws the picture behind the whole client (task 3.1.4), title bar included; it serves a
picture file to the client on `127.0.0.1`. `fit = "cover"` (the default) fills the window and cuts the picture where its
shape is not the window's (CSS `background-size: cover`); `fit = "contain"` shows it whole and
centred, with bars where its shape is not the window's. The cover is set on GPUI's `img`, which
PhoeCord uses for the picture wherever the loader finds it (the loader log's
`background: underlay built ... fit ...` line says which was used); if it is not found the
client's own image element draws the picture whole whatever `fit` says.
The client's surfaces are opaque, so the picture shows only where the theme makes them
translucent: translucent `[colors]` tokens, or `[remap]` for a colour no token sets.

- png, jpg, webp, gif or apng, at most 32 MB (a file; a link is checked only for `https`).
- Drawn as it is: Phoenix cannot blur (the window is drawn opaque, see
  `docs/phase-3/ai/ledger.md`), so a blurred or dimmed background is a picture that is already
  blurred or dimmed.
- A new picture (an edit of `theme.toml`) shows at the next redraw of the whole window, for
  example a resize; until then the old one stays.

## Animated background (Windows)

A GIF, an animated WebP or an APNG **file** as `[background]` `image` plays by itself, and
`effect` names one of four built-in effects, drawn in the theme's own `background-base-lower`,
`background-base-lowest` and `background-brand`. The Themes page has the last word: **Animated
background** is "As the theme says" by default (no built-in theme says anything, so nothing runs),
"None", or an effect over any theme. `config.toml` keeps it in `[background_effect]`:

```toml
[background_effect]
effect = "theme"         # "theme", "none", "gradient", "waves", "stars" or "aurora"
fps = 30                 # the most frames a second, 10 to 60
panels = 65              # how solid Discord's panels are over an effect picked here or by a theme, in percent
pause_unfocused = true   # stand still while another program is in use
```

- **How it is drawn.** Not by Discord: Windows gives every window two composition trees, and
  Discord uses only the upper one. PhoeCord puts a picture of its own into the lower one, with its
  own Direct3D 11 device on its own thread (`crates/phoecord-loader/src/backdrop/`). Discord fills
  every frame with opaque white first, which would hide it: while an effect is on, one hook has the
  frame start empty (`backdrop/clear.rs`). Discord does not draw a frame more than without it. If the graphics device is lost it is made
  anew once; a second loss within a minute, a hang, or any other error turns the background off
  with an `animated background: off: ...` line in `loader.log`, and the panels become solid again.
- **Panels.** Over an effect, the panels that are opaque get thinner, so that the three Discord
  lays on top of one another are `panels` percent solid together. Menus and dialogs stay solid, and
  user settings and the user panel get a solid ground. A Nitro colour theme of Discord's covers the effect. Colours the theme has already made
  translucent are left alone. An animated picture leaves all of it to its theme, as a still one does.
- **When it stands still:** the window is minimized, on another desktop or behind another window;
  another program is in use (a switch); a full-screen game or presentation runs; Windows shows no
  animations (Settings > Accessibility > Visual effects). The last frame stays.
- **Pictures** are read frame by frame, so only the file and the current frame are in memory; at
  most 4K. A frame that asks for 10 ms or less stays 100 ms, as in browsers. An animated **link**
  is not played: save the file next to the theme.
- **Not there:** videos (Discord has no element that plays one cheaply behind its window), shader
  code of a theme's own (a bad shader can hang the graphics driver for the whole computer), and
  Linux and macOS, where a still first frame or `image` shows as before.

## Element rules

`[elements]` styles the client's own panels with CSS rules over Phoenix's element IDs: rounded
islands, borders, gaps, hidden parts, fonts. The language is [`docs/element-rules.md`](../element-rules.md).

```toml
[elements]
file = "islands.elements.css"   # optional: read first, next to theme.toml
css = '''
#sidebar-nav, #user-panels { border-radius: 16px; border: 1px solid #ffffff22; }
#sidebar-nav:hover { border-color: var(--background-brand); }
'''
```

- `var(--token)` reads a `[colors]` token; the CSS's own `:root` variables go over them.
- A bad declaration, rule or at-rule is skipped and reported in the loader log as
  `elements: line <n>: <why>` (the line in `theme.toml`), or `elements: <file>: line <n>: <why>`.
- `phoecord theme elements on|dump|off` records the IDs to write selectors with
  ([RUNBOOK](../RUNBOOK.md) §3i).

## Quick CSS

The user's own element rules and colours over any theme, in `quick.css` beside `config.toml`,
edited on PhoeCord's Themes page or in any editor: [`docs/element-rules.md`](../element-rules.md),
"Quick CSS". `[looks] quick_css = false` in `config.toml` turns it off (the card's switch, or
`phoecord theme quick-css off`).

## From a link

PhoeCord's Themes page in Discord, the setup window's Themes tab ("From a link") and
`phoecord theme install <url>` install a theme from an `https` link: a PhoeCord `theme.toml`, or a
Vencord or BetterDiscord CSS theme, which is converted as "From a Vencord theme" below says. A link
to GitHub's page of a file (`/blob/`) or to a gist becomes the link of the file itself.

- First the name, the author, the size and what does not carry over are shown; nothing is saved
  until you agree. The CLI asks too, unless `--yes`; `--apply` also makes the theme the active one.
- Limits: `https` only (redirects too, at most four), 2 MB, 30 seconds, text only. A link or a
  redirect to an address of your own network is refused. With an upstream proxy set, links are not
  fetched past it.
- The link is kept in `.links.json` in the themes folder. **Check for updates** fetches it again;
  a theme updates by itself (once a day) only when its own switch is on. A theme you edited is not
  overwritten by itself, and when you ask for the update your version is kept as a copy.

## Icon packs

An icon pack replaces Discord's own icons. It is a folder, or a zip of one (a downloaded GitHub
repository too), with a `manifest.json` and SVG files:

```json
{
  "name": "Outline",
  "author": "someone",
  "version": "1.0",
  "icons": {
    "Settings": "svg/settings.svg",
    "Microphone": "svg/mic.svg"
  }
}
```

- `icons` names Discord's icons, `icons/Settings.svg` in the client being `Settings`. The case, `_`,
  `-`, an `ic_mana_` in front and an `Icon` at the end do not matter, so `ic_mana_settings` is the
  same icon. Without `icons`, each SVG file is the icon it is named after.
- A value is a path inside the pack or a `data:image/svg+xml` text. A `manifest.json` whose icons
  are all such texts is a whole pack by itself.
- Discord fills an icon with one colour, the text's: only the shape counts, not the file's colours.
- An icon the pack does not have, or a broken one, stays Discord's own.

Install one on the Themes page (from a link or a file) or with
`phoecord theme icons install <link, zip, manifest.json or folder>`, or put its folder into
`icon-packs` in PhoeCord's data folder. One pack is in use at a time, none by default
(`[looks] icon_pack` in `config.toml`); switching needs no restart. Links have the limits of theme
links, with 8 MB for the zip; a GitHub repository's page is its default branch.

The files are someone else's, so each SVG is checked before it is installed and again before it is
used: at most 64 KB; shapes, groups, gradients, clips and masks only. Pictures, `use`, styles,
scripts, text, entities and any link to something outside the file make that one icon refused.
What was refused, and why, is in `loader.log` and in what the command prints.

Icon packs are drawn on Windows and x86-64 Linux; on macOS the page says they cannot be shown.

## Built-in themes

In [`themes/`](../../themes/) of the repository:

| File | Theme |
|:---|:---|
| `default.toml` | Discord (default): sets nothing, so the client keeps its own colours (its default values are not known yet) |
| `light.toml` | Discord Light |
| `high-contrast.toml` | High Contrast: black surfaces, every text colour at least 7:1 (WCAG AAA) |
| `midnight.toml` | Midnight 2.1.1 by refact0r (MIT): its palette and, as element rules, its layout (rounded panels with gaps, small user panel, 32px top bar, dot window controls, the moon, Figtree from `themes/fonts/`); what is 1:1 and what differs: [`docs/themes/midnight.md`](../themes/midnight.md) |
| `clearvision.toml` | ClearVision v7 by the ClearVision Team (Apache-2.0): its "Sapphire" picture behind the whole client (by link), see-through panels with its shading, its blue accent; what is 1:1 and what differs: [`docs/themes/clearvision.md`](../themes/clearvision.md) |
| `system24.toml` | system24 by refact0r (MIT), from its Discord Phoenix version: its palette and, as element rules, its TUI layout (square panels with thin borders, labels in the borders, DM Mono from `themes/fonts/`); what ships and what differs: [`docs/themes/system24.md`](../themes/system24.md) |
| `catppuccin-latte.toml`, `catppuccin-frappe.toml`, `catppuccin-macchiato.toml`, `catppuccin-mocha.toml` | Catppuccin's four flavours (MIT), colours only: [`docs/themes/catppuccin.md`](../themes/catppuccin.md) |
| `cyberpunk.toml` | Cyberpunk, PhoeCord's own, inspired by bielak's "Cyberpunk 2077" BetterDiscord theme (nothing copied: it has no licence): neon red lines, cyan text, yellow mentions and selection, black and wine panels, square boxes with a cut corner, Rajdhani from `themes/fonts/`; what it does and can't: [`docs/themes/cyberpunk.md`](../themes/cyberpunk.md) |
| `modern-glass.toml`, `modern-glass-light.toml` | Modern Glass, PhoeCord's own, inspired by Alexis Modern by AlexisJonsson and its Revamped version by hxntxihero (nothing copied: they have no licence): one flat base, the chat a rounded card, a pill message box, a floating dock, a near-white or near-black accent; the light one is for Discord's Light appearance; what matches and what can't be done: [`docs/themes/modern-glass.md`](../themes/modern-glass.md) |
| `dark-matter.toml` | Dark Matter by Tropical and Hammock (MIT): dark blue-black panels, an ice blue accent; without its picture, whose author is not known: [`docs/themes/dark-matter.md`](../themes/dark-matter.md) |
| `discord-plus.toml` | Discord+ by PlusInsta (MIT): plum panels with round corners and gaps over its own sunset picture (by link): [`docs/themes/discord-plus.md`](../themes/discord-plus.md) |
| `not-another-anime-theme.toml` | NotAnotherAnimeTheme by puckzxz (Unlicense): one dark shade over the whole window, a green accent; without its pictures, whose artists are not named: [`docs/themes/not-another-anime-theme.md`](../themes/not-another-anime-theme.md) |

A built-in theme an update adds is written to the themes folder at start and when the Themes page
opens, only when PhoeCord never wrote it before: one you deleted stays deleted and an edited copy
is never touched. The setup's Themes tab lists them with **Apply** and **Open in the editor**.

## From a Vencord theme

```
phoecord theme import Midnight.theme.css --out midnight.toml
```

A Vencord theme is CSS for the web client. What carries over to a native palette are its colour
variables (`--background-primary: #313338;` on `:root`, `.theme-dark` and so on); `var(--x)`
references inside the file are followed. Everything else (selectors, layout, fonts, images,
`@import`ed files) has no counterpart and is not read, with one exception: a theme that
`@import`s Midnight's module gets that module's colour rules (read from an excerpt PhoeCord
carries) under the theme file's own variables, and `--colors: off` turns them off. A variable
named like a palette token (`--control-primary-background-hover`) feeds that token. A theme's `@param` settings (`@param <name> <type> <default>` in its header, read as `var(--param-<name>)`) take their defaults. The element
rules a Vencord theme would need are written by hand in `[elements]`.

The command prints, on the error stream:

- **No palette token for:** colour variables that map to no Phoenix token;
- **Skipped:** mapped variables whose value is not a colour PhoeCord reads (`var()` to a variable
  the file does not define, a gradient, a keyword).

Without `--out` the theme is printed. `--name` sets its name (default: the file name).

The variables it knows, by token:

| Token | Discord CSS variables |
|:---|:---|
| `background-base-low` | `--background-primary`, `--background-base-low`, `--bg-base-primary` |
| `background-base-lower` | `--background-secondary`, `--background-base-lower`, `--bg-base-secondary` |
| `background-base-lowest` | `--background-tertiary`, `--background-base-lowest`, `--bg-base-tertiary` |
| `background-secondary-alt` | `--background-secondary-alt` |
| `background-surface-high` | `--background-floating`, `--bg-surface-overlay` |
| `text-default` | `--text-normal`, `--text-default`, `--text-primary` |
| `text-muted` | `--text-muted`, `--text-secondary` |
| `text-link` | `--text-link` |
| `background-brand` | `--brand-experiment`, `--brand-500`, `--brand-new-500` |
| `status-online` | `--green-360` |
| `status-positive` | `--status-positive` |
| `status-warning` | `--status-warning`, `--yellow-300` |
| `status-danger` | `--status-danger`, `--red-400` |

When several of them are in one file, the last one wins, as in CSS. Colours set for the light
appearance only (`.theme-light`, `@media (prefers-color-scheme: light)`) count only where nothing
else in the file sets them.
