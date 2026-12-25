// FAQ copy in English, Russian and Turkish: a change goes into all three (content.test.ts checks). Facts come from README.md, docs/TERMS.md, SECURITY.md and docs/RUNBOOK.md;
// when those change, update the answers here. Inline formatting: `code`, **bold**, [text](url).
import type { Lang } from "../i18n";
import { CANARY, MACOS, STABLE, STABLE_OLDER, list } from "./builds.ts";

export interface QA { q: string; a: string }
export interface Category { id: string; title: string; items: QA[] }

const REPO = "https://github.com/Nanda070/phoecord";
const DC = "https://discord.gg/dV3pVd2aDY";

export const FAQ: Record<Lang, Category[]> = {
  en: [
    {
      id: "basics",
      title: "The basics",
      items: [
        {
          q: "What is PhoeCord?",
          a: "PhoeCord is a free, open-source mod for Discord's native desktop client (Project Phoenix, built with Rust and GPUI). It also works with today's Discord. It adds plugins and themes, the way Vencord does for the Electron client. License: GPL-3.0-or-later.",
        },
        {
          q: "What is Discord Phoenix?",
          a: "Phoenix is Discord's new native desktop client: a compiled Rust program instead of a JavaScript app. That is why Vencord cannot patch it, and why PhoeCord works differently from it.",
        },
        {
          q: "How is PhoeCord different from Vencord?",
          a: "Vencord patches JavaScript inside Electron. Phoenix has no JavaScript to patch, so PhoeCord works in two layers: a local **network** layer that rewrites Discord's REST and Gateway traffic, and a small in-process **UI** layer (the loader) for themes, settings pages and on-screen plugins. Plugin names match Vencord's, so your settings import one to one.",
        },
        {
          q: "Does it work with the Discord I use now (Electron)?",
          a: "Partly. The network layer works with the ordinary Discord (Stable, PTB, Canary) and covers 80+ plugins, fully or in their data part (180 plugins work in all, counting the on-screen ones). Everything PhoeCord draws on screen (its settings pages, themes, menu entries, buttons, windows) needs Discord Phoenix on Windows or Linux (and, since 1.2.0, on macOS with Apple Silicon); on the Electron client PhoeCord stays network-only.",
        },
        {
          q: "Is it free?",
          a: "Yes, completely. No ads, no accounts, no subscriptions. The code is GPL-3.0-or-later; the plugin SDK and the plugin contract (`wit/`) are MIT.",
        },
        {
          q: "Who makes it?",
          a: "PhoeCord is made by Cheterin Group, led by Nanda, with contributors on GitHub. See the [Credits](/credits) page.",
        },
        {
          q: "Is it official or affiliated with Discord or Vencord?",
          a: "No. PhoeCord is unofficial and not affiliated with, endorsed by or supported by Discord Inc., Vencord or Zed Industries.",
        },
      ],
    },
    {
      id: "safety",
      title: "Safety and rules",
      items: [
        {
          q: "Can I get banned for using it?",
          a: "Modifying the Discord client is against Discord's Terms of Service, as with Vencord and every other client mod. Discord may limit, suspend or ban an account that uses one. You accept that risk when you install PhoeCord; the team cannot restore a banned account. Plugins that do many actions at once (mass delete, mass send, mass join) raise the risk.",
        },
        {
          q: "Does PhoeCord collect my data? Is there telemetry?",
          a: "No telemetry, no analytics, no accounts, and nothing is sent to the developers. PhoeCord itself connects to the internet for three things: its update check on GitHub (at most once an hour, you can turn it off), a newer Discord Phoenix build on Discord's servers when you start a Phoenix that PhoeCord installed (Windows), and the community plugin catalog on GitHub when you open it. Some plugins use a service of their own while they are on (for example Translate or USRBG); the plugin's page names it. TimezoneDB, while on with `lookUp` (the default), sends the Discord user ids of message authors, and of people whose local time you ask for, to `timezonedb.catvibers.me`; turn `lookUp` off to keep to your own list.",
        },
        {
          q: "Why does it install a certificate?",
          a: "To read Discord's API and Gateway traffic on your computer, PhoeCord runs a local proxy and shows the client a certificate from its own local certificate authority (CA). That CA is created on your machine on first run, never leaves it, is unique to your install, and is limited by an X.509 name constraint to `discord.com`, `discordapp.com`, `discord.gg` and their subdomains. It cannot impersonate your bank or any other site. Remove it any time with `phoecord untrust`.",
        },
        {
          q: "Can PhoeCord read my password or my token?",
          a: "It never asks for your password. To let plugins call Discord's API the way the client does, PhoeCord keeps the `Authorization` header of your own client's latest request (one per signed-in account) in memory only: never on disk, never in logs, never given to a plugin (plugins get only the answer). It is dropped after 30 minutes without client traffic or when Discord answers 401.",
        },
        {
          q: "Is my traffic decrypted?",
          a: "Only Discord's API and Gateway traffic, on your computer, by the local proxy. Everything else (CDN, media, voice, other sites) goes through a plain tunnel that PhoeCord does not decrypt. The proxy accepts connections from `127.0.0.1` only.",
        },
        {
          q: "How do I know a download is genuine?",
          a: "Every release has a `SHA256SUMS` file, and `SHA256SUMS` is signed with one of PhoeCord's minisign release keys (since 1.0.0 the second one). Check the hash of your file against it, and check the signature with `minisign -Vm SHA256SUMS -p update-key-2.pub` (`update-key.pub` for 0.10.4 and older; both are in `crates/phoecord-installer/` in the repository). Only download from [phoecord.dev](/download) or the [GitHub releases](" + REPO + "/releases).",
        },
        {
          q: "I found a vulnerability or a leak. What do I do?",
          a: "Report it privately, never in a public issue: DM `nandak070` on Discord, as described in [SECURITY.md](" + REPO + "/blob/main/SECURITY.md).",
        },
      ],
    },
    {
      id: "install",
      title: "Installing and updating",
      items: [
        {
          q: "Which systems are supported?",
          a: "Windows 10 and 11 (x64), macOS 13 Ventura or later (Apple Silicon only; Intel Macs build from source since 0.10.1) and Linux x86_64 (`.deb` for Debian, Ubuntu, Mint; `.rpm` for Fedora, openSUSE). Other Linux distributions can use the command-line archive. PhoeCord's on-screen part in Discord Phoenix runs on Windows, on Linux (since 1.0.0, Phoenix Stable) and on macOS with Apple Silicon (since 1.2.0, with fewer on-screen plugins).",
        },
        {
          q: "Which file do I download?",
          a: "Windows: `PhoeCord_<version>_x64-setup.exe`. Mac with Apple Silicon (M1 and newer): `..._aarch64.dmg`. Intel Mac: no installer since 0.10.1, [build from source](/wiki#build). Debian, Ubuntu, Mint: `..._amd64.deb`. Fedora, openSUSE: `..._x86_64.rpm`. The `phoecord-*` archives are the command-line tool (with the Linux loader beside it), no window. The [Download](/download) page links the right file for you.",
        },
        {
          q: "Windows says \"Windows protected your PC\". Is that normal?",
          a: "Yes. Releases have no publisher certificate, so SmartScreen warns. Click **More info**, then **Run anyway**. First check the file against `SHA256SUMS` with `Get-FileHash .\\<file> -Algorithm SHA256`.",
        },
        {
          q: "macOS says the app is blocked or \"damaged\".",
          a: "PhoeCord has no Apple developer certificate, so macOS blocks it the first time. Open it once, press **Done**, then go to System Settings, Privacy and Security, and press **Open Anyway** (older macOS: right-click the app, choose **Open**, then **Open** again). If Discord Phoenix is not listed in PhoeCord, allow PhoeCord under Privacy and Security, **Full Disk Access** (after updating to 1.5.10 or newer, remove it from that list and add it once more). Step by step: [Installing and updating](/wiki#install). As a last resort run `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` in Terminal.",
        },
        {
          q: "My antivirus flags `version.dll` (Windows Defender: `Trojan:Win32/Posilod`).",
          a: "`version.dll` (in PhoeCord's `loader` folder) is PhoeCord's loader, the part that runs inside Discord Phoenix. Discord loads it instead of Windows' own `version.dll` and it then works inside Discord's process; real malware uses the same trick, so Microsoft's cloud heuristic (the `!cl` in the name) flags any unsigned file that does it. If the file's hash matches `SHA256SUMS`, it is a false positive. Until the vendor clears it: Windows Security → Virus & threat protection → **Protection history**, restore the file, then add `%LOCALAPPDATA%\\PhoeCord` under **Exclusions**. Tell us the release and the detection name in [Discord](" + DC + ") so it can be submitted to the vendor. If the hash does not match, do not run it and report it privately.",
        },
        {
          q: "Does it update itself?",
          a: "Yes. At most once an hour an installed PhoeCord checks GitHub for a new published release (in the background of the PhoeCord window and of its proxy, and a few seconds after Discord has started through the shortcut), downloads the installer and checks it against `SHA256SUMS` and its signature. It installs it the next time you start Discord through PhoeCord's shortcut while no Discord is open (Windows shows a small \"Updating PhoeCord\" window while the setup runs, then Discord opens on the new version), or when the PhoeCord window or its background proxy starts, or in the background once Discord is closed. It never updates in the middle of a session. Inside Discord a note says **PhoeCord <version> is ready** within seconds of the download and how to get it (restart Discord, Ctrl+R on Windows: the update installs before the client starts), and after an update another one links to what's new. To check right away, press **Check for updates** in the PhoeCord window's Settings (1.0.4 and newer). Command-line archives and source builds are never updated automatically.",
        },
        {
          q: "How do I stop automatic updates?",
          a: "Turn off \"Install updates automatically\" in the window's Settings, or put `[update] auto = false` in `config.toml`. `phoecord upgrade` still checks when you ask.",
        },
        {
          q: "How do I update by hand?",
          a: "Install the new file over the old one: run the new setup (it keeps your settings), drag the new app into Applications, or install the new `.deb`/`.rpm`. Settings, the CA and plugins live in the data folder and stay.",
        },
        {
          q: "How do I uninstall it?",
          a: "Windows: Settings, Installed apps, remove PhoeCord. macOS and Linux: press **Uninstall** in the PhoeCord window (or run `phoecord uninstall`) first, then move the app to the Bin or run `sudo apt remove phoecord` / `sudo dnf remove phoecord`. It removes the certificate, the autostart entry, the shortcuts, PhoeCord's logs and the files it added. Your `config.toml`, themes and plugin packages stay until you delete them.",
        },
      ],
    },
    {
      id: "using",
      title: "Using it",
      items: [
        {
          q: "How do I get Discord Phoenix?",
          a: "If Discord offers you early access: open Discord, then **Settings → Phoenix → Switch to Phoenix**. Discord restarts into Phoenix. From then on start it with the **Discord Phoenix (PhoeCord)** shortcut (Start menu or desktop): PhoeCord loads only when it starts Phoenix itself, Discord's own shortcut starts Phoenix without it. You can switch back in the same place; it applies to this PC only. No **Phoenix** page in your settings? Open the PhoeCord app, tab **Install**, and press **Install Discord Phoenix** (Stable, or choose Canary). It downloads Discord's own package, checks its SHA-256, installs it and adds shortcuts that open it through PhoeCord. In a terminal: `phoecord phoenix install`.",
        },
        {
          q: "Which Discord Phoenix builds are supported?",
          a: "On Windows: **Stable " + STABLE + "** (the default; it is also Discord's early-access Phoenix, opened with the **Discord Phoenix (PhoeCord)** shortcut); the older " + list(STABLE_OLDER, "en") + " still work; and **Canary** " + list(CANARY, "en") + ". On Linux: the same Stable builds. On macOS (Apple Silicon): Stable " + list(MACOS, "en") + ". A newer build usually works at once, because PhoeCord finds its hooks in Discord's own code; if it cannot find them, Discord opens without plugins (gate-only) until a PhoeCord update. Development builds are not supported.",
        },
        {
          q: "How do I start Discord with PhoeCord?",
          a: "With the **Discord Phoenix (PhoeCord)** shortcut (PhoeCord makes it again if it is gone; to keep the desktop one gone, turn off **Keep a shortcut on the desktop** in the PhoeCord window's Settings, which updates and Phoenix installs honour since 1.4.0), or with **Open Discord** in the PhoeCord window. From a terminal: `phoecord launch --channel phoenix` (`--release stable|canary`, Stable is the default; `--build latest` downloads the newest build first). The ordinary Discord starts with `phoecord launch --channel stable` (also `ptb`, `canary`). With several clients installed and no `--channel`, `launch` lists them and stops instead of guessing.",
        },
        {
          q: "What works on Phoenix?",
          a: "PhoeCord's own section in Discord's settings (**Plugins** with Vencord's filters, **Themes**, **Backup & Restore** and pages of plugins such as Experiments, BetterSessions, ImplicitRelationships and QuestMaster), themes, PhoeCord's entries with their own icons in the message, user and channel menus, buttons in the chat bar, toasts, plugin windows, and many on-screen plugins such as MessageLogger, PinDMs, PermissionsViewer, CallTimer, ShowConnections and ViewIcons, besides every network plugin. The [plugin list](/plugins) shows each plugin's status.",
        },
        {
          q: "What does not work yet?",
          a: "Some plugins work only on Windows so far, and some have parts that are not ported: the plugin's page says so, and the Plugins page marks a part that is off on your Discord build. In a server's menu PhoeCord's entries sit in one \"PhoeCord\" submenu. A click on a member-list row opens no profile and no menu: that is Phoenix's own issue (it happens without PhoeCord's plugins too), so click the author of a message or open the DM instead. A newer Canary may start gate-only until it is supported.",
        },
        {
          q: "Does PhoeCord run in Discord Phoenix on Linux?",
          a: "Yes, since 1.0.0, on Discord Phoenix **Stable** (x86_64): " + list([STABLE, ...STABLE_OLDER], "en") + ". Install the `.deb` or `.rpm`, open **PhoeCord** from the app menu, press **Install PhoeCord**, and start Discord with the **Discord Phoenix (PhoeCord)** entry. PhoeCord's settings pages, plugin entries in the right-click menus, profile sections, plugin windows, themes and most of the plugins' parts in the chat work there (thanks to mKonic and VitzS7 for the port work); it runs through the proxy, so the certificate must be trusted (NSS `certutil`). Not on Linux: the in-process transport, the owner crown, streamer mode's automatic switch, CharacterCounter and what a plugin's page calls Windows only. Phoenix itself needs `libxkbcommon-x11`.",
        },
        {
          q: "How do I turn plugins on and off?",
          a: "On Phoenix: in Discord's own settings, PhoeCord's section at the end of the sidebar, page **Plugins**. Anywhere: on the **Plugins** tab of the PhoeCord window, or with `phoecord enable <id>`, `phoecord disable <id>` and `phoecord toggle <id>`. Only `no_track` is on by default; everything else is off until you turn it on. `phoecord plugins` lists them.",
        },
        {
          q: "What do the `/phoecord` commands do?",
          a: "Many plugins with a data side answer in chat through a `/phoecord ...` command (for example `/phoecord members`, `/phoecord tags`, `/phoecord sessions`). The answer is a local message that only you see.",
        },
        {
          q: "Where are my settings?",
          a: "In `config.toml` in PhoeCord's data folder, plus the Settings in the PhoeCord window and, on Phoenix, PhoeCord's section in Discord's settings (PhoeCord, Plugins, Themes, Backup & Restore). `phoecord paths` prints where the config, the CA and the plugins are; the logs are in the same data folder.",
        },
        {
          q: "Can I move my Vencord settings over?",
          a: "Yes. Plugin names match Vencord's, so the \"Import from Vencord\" button on the installer's Plugins tab (or `phoecord import-vencord`) switches on your plugins and copies their settings. Vencord themes convert with `phoecord theme import <theme.css>`; it also lists what does not carry over.",
        },
        {
          q: "Discord opens without PhoeCord after I sign in to Windows.",
          a: "Since 1.0 PhoeCord replaces Discord's own autostart with \"Open Discord with PhoeCord at sign-in\" (on by default; a switch in the PhoeCord app's Settings, or `phoecord autostart discord on|off`). If Discord's own \"Open Discord\" setting puts its entry back, PhoeCord removes it again the next time it starts.",
        },
        {
          q: "Which plugins are available?",
          a: "Every Vencord plugin that makes sense on a native client, plus extra ones, mapped one by one with its status. See the [plugin list](/plugins) (searchable, always built from the repository).",
        },
        {
          q: "Why is a plugin marked Planned or Partial?",
          a: "Nearly every plugin is built. \"Ready\" works today, \"Partial\" works in part (the plugin's page says what is missing), \"Planned\" is not built yet. A card also names the release the plugin came with.",
        },
        {
          q: "Can I use it with a VPN, zapret or behind a proxy?",
          a: "Yes, with one setting. PhoeCord's proxy connects to Discord itself, outside your VPN app's per-app rules. Set `upstream = \"socks5://127.0.0.1:1080\"` (or `http://host:port`) in `config.toml` to send its connections through the same tunnel, then check with `phoecord selftest`. Credentials in the upstream address are not supported. The update check does not use `upstream`.",
        },
        {
          q: "Does it work together with other mods?",
          a: "On Phoenix it can load another mod's DLL next to its own loader: `phoecord launch --channel phoenix --also-inject <DLL>` (repeatable) or `[phoenix] also_inject` in `config.toml`.",
        },
        {
          q: "Discord updated Phoenix and PhoeCord is gone. What now?",
          a: "Close Discord fully (also from the tray) and start it with the **Discord Phoenix (PhoeCord)** shortcut: it always starts the newest Phoenix with PhoeCord. If that build is not supported yet, Discord opens gate-only, without plugins, until the next PhoeCord update.",
        },
        {
          q: "How do I get the newest Phoenix?",
          a: "The early-access Phoenix is updated by Discord itself, and the shortcut starts the new one. A Phoenix PhoeCord installed follows its release by itself: each start looks for a newer build, downloads it in the background (checked against Discord's SHA-256) and uses it next time, once it passes PhoeCord's check; until then you stay on the previous one. In the app, tab **Install**, card **Discord build**, choose **Stable** or **Canary** and press **Update to …**; from a terminal, `phoecord launch --channel phoenix --release canary --build latest`.",
        },
        {
          q: "What is gate-only?",
          a: "Phoenix started without plugins, without the proxy and without PhoeCord's hooks (on a Phoenix PhoeCord installed, only its access-screen bypass stays). PhoeCord does it by itself on a Discord build it cannot find its hooks on (for example a newer Canary), so a new build still opens. The app's Settings has **Gate-only start** (Automatic, Always, Never); `phoecord launch` takes `--gate-only` and `--full`.",
        },
        {
          q: "Why is a plugin or a section gone?",
          a: "Some were removed because Phoenix does the job itself or they no longer did anything: the QuickDelete plugin in 0.10.3 (deleting your own message by click is MessageClickActions' job), in 0.10.4 BetterActivities' \"Activities\" section in profiles (Phoenix's profile card shows the activity) and MutualGroupDMs' section in the profile popout (Phoenix's full profile has its own \"Mutual Groups\" tab), and in 1.0.3 fifteen plugins the owner chose not to keep: ServerInfo, FavoriteAnything (Discord has favorites itself), localDevBadges, NotificationVolume, VcNarrator, Questify, OpenInApp, BetterRoleContext, BetterFolders, CollapseChannels, BlurNSFW, FontChanger, IgnoreActivities, AutoDNDWhilePlaying and CustomIdle, with their `/phoecord` commands. NotificationVolume is back since 1.4.4 and BetterRoleContext since 1.5.6. CustomRPC is archived: not listed and impossible to switch on, its code is kept. Translate's button in the chat bar went too and is back since 1.5.8 as a setting, off by default (**Show a button in the chat bar**). Its entry in a message's menu stays, and it has a button in Discord's own message toolbar (on Windows since 1.4.4, on Linux since 1.5.8). Settings left for them in `config.toml` are ignored.",
        },
        {
          q: "Where are Experiments and Sessions?",
          a: "They are pages in PhoeCord's section of Discord's own settings, listed while the Experiments or BetterSessions plugin is on.",
        },
        {
          q: "How do I hide a plugin's chat bar button?",
          a: "In Discord's settings open PhoeCord's **Plugins** page and press **Manage plugin UI elements**: each button a plugin puts over the chat box has a switch there. Since 1.4.4 FakeDeafen and GameActivityToggle (its button is in the account panel) also have **Show a button** in their own settings (`showButton`).",
        },
        {
          q: "MessageLogger: how do I get red text, and where is the edit history?",
          a: "Open PhoeCord's **Plugins** page, MessageLogger's settings. **Deleted messages** is **Red background** by default (the message stays in place under a dim red tint, as in Vencord); choose **Red text** for red text, or **Off** to keep none. **Edit history** is **Behind a \"History\" link** by default; **Below the message** shows the earlier versions without a click, and **Off** keeps none. (Vencord's look, above the text, is only in `config.toml`: `editHistory = \"above\"` under `[plugins.message_logger]`; on current Discord builds many messages still show it below.) **Collapse deleted messages** folds deleted ones. These are read when the client starts, so restart Discord after changing them. Your own deleted messages stay too, and a kept message never pings you.",
        },
        {
          q: "How do PinDMs categories work?",
          a: "Right-click a DM: all of PinDMs' lines are in one **Pin DMs ›** submenu (up to 15 categories, plus New category and Edit categories). Click a category's header to collapse or open it: a collapsed category leaves no gap, and opening it shows its DMs at once.",
        },
        {
          q: "Do themes update themselves?",
          a: "The shipped themes (Default, High Contrast, Light, Midnight, since 1.3.9 ClearVision, system24 and the four Catppuccin flavours, since 1.4.1 Cyberpunk, since 1.4.4 Modern Glass and Modern Glass Light, and since 1.6.0 Dark Matter, Discord+ and NotAnotherAnimeTheme) do, since 1.0.5: when PhoeCord ships a newer version and you have not edited the file, it is replaced on the next start. A theme you edited is left as it is; delete `high-contrast.toml` or `light.toml` in your themes folder to get the new one. A shipped theme that is new (for example Cyberpunk) appears on the Themes page by itself, unless you deleted it before. Since 1.2.0 Midnight brings Midnight's layout too (rounded islands, the small user panel, window control dots): pick it in PhoeCord's Themes with Discord's **Settings → Appearance** on **Dark**.",
        },
        {
          q: "Does PhoeCord work in Discord Phoenix on macOS?",
          a: "Yes, on Apple Silicon. The on-screen part runs there since 1.2.0 (Discord Phoenix Stable " + list(MACOS, "en") + "): `phoecord launch --channel phoenix`, or the `Discord <channel> (PhoeCord)` app in `~/Applications` that the setup makes, starts a re-signed copy of Phoenix with PhoeCord's settings page, themes (with a background picture), plugin entries in the right-click menus since 1.3.0 and the plugins that were found on arm64; plugins not ported to Apple Silicon yet stay off there. If Discord says \"Build expired\", turn on **Keep using a Discord build that has expired** on PhoeCord's page in Discord's settings (off by default).",
        },
        {
          q: "Why does a plugin's entry show only on some messages?",
          a: "Since 1.0.3 PhoeCord draws a plugin's entry in a message's menu only where it fits: Silent Delete on your own messages, Image File Names, Search Image and Zoom image on messages with an image, Copy File Contents on messages with a text file, Picture in Picture on messages with a video, Download Attachments on messages with attachments, Hide or Show Media on messages with attachments, embeds, stickers or components, and Copy Emoji Markdown and Emoji... on messages with a custom emoji. Silent Delete does not show on another person's message even if you may manage messages.",
        },
        {
          q: "My Nitro colour theme turned grey.",
          a: "That is ClientTheme. With its default colour it repaints Discord's own Nitro colour theme grey. Turn ClientTheme off on the **Plugins** page (restart Discord if the grey stays) and your theme comes back.",
        },
        {
          q: "I picked a PhoeCord theme and nothing changed.",
          a: "Check Discord's own colour theme in **Settings → Appearance**. A Nitro colour theme (for example Midnight Blurple) paints its own backgrounds over PhoeCord's palette, so the theme loads but hardly shows. Switch Discord to **Dark** or **Light**. PhoeCord says so on its Themes page when it sees this.",
        },
        {
          q: "Emojis and GIFs say they are off while Game Mode is active.",
          a: "Turn on AlwaysAnimate and restart Discord. Animated emojis, GIFs, stickers, server icons and banners then move whatever your settings say, also when Discord is not the focused window, and PhoeCord switches Game Mode off inside the client. Your account's own settings are not changed: turn the plugin off and restart to get them back.",
        },
        {
          q: "Is there a character counter?",
          a: "Yes: CharacterCounter (off by default) shows a muted \"152/2000\" in the chat bar's button row (4000 with Nitro), turning yellow, orange and red as you near the limit. It works on Windows in Discord Phoenix Stable; it is not on Linux or macOS. If it ever misbehaves, start Discord with the environment variable `PHOECORD_DRAFT_READER=off`.",
        },
        {
          q: "USRBG banners are missing, or a banner does not move.",
          a: "Update PhoeCord, check that USRBG is on, and restart Discord after switching it. Animated (GIF) banners play too.",
        },
        {
          q: "Is there a portable version?",
          a: "Yes, on Windows. PhoeCord Portable (Discord Phoenix with PhoeCord in one folder, no installer, no admin rights) has its own [repository](https://github.com/Nanda070/phoecord-portable). Unzip it anywhere and run `PhoeCord Portable.exe`: it downloads PhoeCord and Discord Phoenix on first start, updates itself and keeps your data in its `data` folder. Only the local certificate is outside it: Windows asks you to allow it once per PC. It writes `data\\phoecord\\portable.log` if something stalls. The [Download](/download) page links the zip.",
        },
        {
          q: "What languages does it speak?",
          a: "The installer, the window, PhoeCord's pages in Discord and the plugins come in English, Russian, Polish (since 1.0.8), Spanish (since 1.4.1) and Turkish (since 1.5.6): the system's language is picked, and you can change it in the settings. Some plugins' `/phoecord` answers are in English only. This site, the [guides](/guides) included, is in English, Russian and Turkish.",
        },
      ],
    },
    {
      id: "problems",
      title: "Something is broken",
      items: [
        {
          q: "Discord says \"connecting\" forever.",
          a: "Is the proxy running (`phoecord run`)? Is the port free (`listen` in `config.toml`)? If the message is \"address used by another program\", something else holds the port: change `listen`. Start Discord with `phoecord launch` rather than directly.",
        },
        {
          q: "Certificate or TLS errors in the client.",
          a: "The local CA is not trusted. Run `phoecord trust` and restart Discord. On Linux the NSS `certutil` tool must be installed; Flatpak and Snap have their own NSS databases. If Discord restarts in a loop or never finishes \"Starting\", this is the usual cause.",
        },
        {
          q: "It works in the browser but not in the app.",
          a: "The app was started without the proxy. Quit Discord completely and start it through PhoeCord (`phoecord launch` or the shortcut).",
        },
        {
          q: "A plugin does nothing.",
          a: "Gateway plugins start when Discord reconnects: restart Discord with **Restart Discord** on PhoeCord's page in Discord's settings (on Windows Ctrl+R does the same). Look for `config not reloaded` in the log: it means the TOML has an error. Check that the plugin is on in `phoecord plugins`.",
        },
        {
          q: "Plugins broke after a Discord update.",
          a: "Start Discord with the **Discord Phoenix (PhoeCord)** shortcut first. If Discord opens without plugins, the new build is not supported yet and started gate-only: it is expected, and a PhoeCord update brings support. Network plugins rarely break; `phoecord selftest` checks REST and Gateway against the real Discord with no login.",
        },
        {
          q: "Discord opens on a \"No Access\" screen.",
          a: "Update PhoeCord (it updates itself, or install the new file over the old one) and start Discord with the **Discord Phoenix (PhoeCord)** shortcut. If you still see it, send `%LOCALAPPDATA%\\PhoeCord\\loader.log`.",
        },
        {
          q: "New messages give no notification and no sound.",
          a: "On Windows, on accounts Discord itself has not let into Phoenix, Discord held these notifications back. PhoeCord 1.4.4 lets them through: update it and restart Discord. If they are still missing, check Discord's notification settings, mutes and Do Not Disturb, then send the line of `%LOCALAPPDATA%\\PhoeCord\\loader.log` that starts with `message_alerts:`.",
        },
        {
          q: "Phoenix shows \"This app isn't available for your account\".",
          a: "Phoenix was started without PhoeCord. Close it and start it from the PhoeCord window or the **Discord Phoenix (PhoeCord)** shortcut (Discord's own shortcut starts Phoenix without PhoeCord).",
        },
        {
          q: "The client crashes on start with the loader installed.",
          a: "Start it once with `phoecord launch --channel phoenix --gate-only` and file a bug with the client version and `loader.log`: a hook is wrong for that build.",
        },
        {
          q: "An update was refused.",
          a: "Nothing was installed, and that is by design: the download did not match `SHA256SUMS`, or `SHA256SUMS` was not signed with one of PhoeCord's release keys. **PhoeCord 0.10.3 and older** know only the first key and cannot verify releases since 1.0.0 (\"SHA256SUMS.minisig does not verify with PhoeCord's key\"): install the latest version once by hand from [phoecord.dev](/download), after that updates install by themselves. Otherwise run `phoecord upgrade` again; if it keeps failing, report it privately, with the release and file name.",
        },
        {
          q: "Where do I find the logs?",
          a: "To send logs for a bug report, press **Collect logs** in the PhoeCord window (Windows and macOS): the zip in Downloads holds PhoeCord's logs and, on Windows, Discord Phoenix's own, with tokens, cookies, e-mails and phone numbers hidden. By hand: `phoecord.log` and `launch.log` are in the data folder (`phoecord paths` prints its files), and on Windows the loader writes `%LOCALAPPDATA%\\PhoeCord\\loader.log`. For more detail run `phoecord run` with the environment variable `PHOECORD_LOG=phoecord=debug`. (`phoecord log` is something else: it lists the deleted and edited messages MessageLogger kept.) Never post logs that contain private data without checking them first.",
        },
        {
          q: "How do I report a bug?",
          a: "Open an [issue](" + REPO + "/issues) or ask in [Discord](" + DC + "). Say when it started (UTC), your Discord client and version, your PhoeCord version, what you see and what the log says.",
        },
      ],
    },
    {
      id: "plugins",
      title: "Writing plugins",
      items: [
        {
          q: "Can I write my own plugin?",
          a: "Yes. Third-party plugins are WASM components, written in Rust or TypeScript (any language that can produce a component works). You do not rebuild PhoeCord: drop the package in `plugins/<id>/` or run `phoecord install`. See the [wiki](/wiki#plugin-dev) and the [plugin guide](" + REPO + "/tree/main/docs/plugins).",
        },
        {
          q: "Is the Plugin API stable?",
          a: "Plugin API v1 is frozen: a plugin built today keeps loading in every later 1.x PhoeCord. Additions are made without breaking existing plugins.",
        },
        {
          q: "Are third-party plugins safe?",
          a: "WASM plugins run in a sandbox with no files, network or process access, only through the host API and only with the `rights` their `plugin.toml` lists (none by default). You see what a plugin asks for and approve it before installing. Each event has a time limit and a 32 MiB memory limit. Native plugins have full rights: install them only from sources you trust.",
        },
        {
          q: "How do I port a Vencord plugin?",
          a: "Port it as a built-in Rust plugin, adapting the code with attribution (both projects are GPL-3.0-or-later). The step-by-step guide is [PORTING_PLUGINS.md](" + REPO + "/blob/main/docs/PORTING_PLUGINS.md).",
        },
        {
          q: "How do I contribute?",
          a: "Fork, branch, open a pull request: see [CONTRIBUTING.md](" + REPO + "/blob/main/CONTRIBUTING.md). Plugins, tests, fixtures, docs and research are open to everyone. Every pull request is reviewed and merged by Nanda.",
        },
        {
          q: "How do I get my plugin into the catalog?",
          a: "Package it, fill in `plugin.toml`, and follow the publishing guide in the repository (`docs/plugins/publishing.md`, `catalog/README.md`). The catalog review checks the rights you ask for: ask for the least.",
        },
      ],
    },
  ],
  ru: [
    {
      id: "basics",
      title: "Основы",
      items: [
        {
          q: "Что такое PhoeCord?",
          a: "PhoeCord: бесплатный мод с открытым кодом для нативного клиента Discord (Project Phoenix, написан на Rust и GPUI). Он работает и с нынешним Discord. Добавляет плагины и темы, так же как Vencord для Electron-клиента. Лицензия: GPL-3.0-or-later.",
        },
        {
          q: "Что такое Discord Phoenix?",
          a: "Phoenix: новый нативный клиент Discord для компьютера: скомпилированная программа на Rust вместо приложения на JavaScript. Поэтому Vencord не может его патчить, и поэтому PhoeCord работает иначе.",
        },
        {
          q: "Чем PhoeCord отличается от Vencord?",
          a: "Vencord патчит JavaScript внутри Electron. В Phoenix JavaScript нет, поэтому PhoeCord работает в два слоя: локальный **сетевой** слой, который переписывает REST- и Gateway-трафик Discord, и небольшой **UI-слой** внутри процесса (загрузчик) для тем, страниц настроек и экранных плагинов. Названия плагинов совпадают с Vencord, поэтому настройки переносятся один в один.",
        },
        {
          q: "Работает ли он с моим нынешним Discord (Electron)?",
          a: "Частично. Сетевой слой работает с обычным Discord (Stable, PTB, Canary) и покрывает 80+ плагинов, целиком или в части данных (всего с экранными работает 180 плагинов). Всё, что PhoeCord рисует на экране (свои страницы настроек, темы, пункты меню, кнопки, окна), требует Discord Phoenix на Windows или Linux (и с 1.2.0 на macOS с Apple Silicon); в Electron-клиенте PhoeCord остаётся только сетевым.",
        },
        {
          q: "Это бесплатно?",
          a: "Да, полностью. Без рекламы, аккаунтов и подписок. Код под GPL-3.0-or-later; SDK плагинов и контракт плагинов (`wit/`) под MIT.",
        },
        {
          q: "Кто это делает?",
          a: "PhoeCord делает Cheterin Group во главе с Nanda, а также участники на GitHub. См. страницу [Авторы](/ru/credits).",
        },
        {
          q: "Это официальный проект? Связан ли он с Discord или Vencord?",
          a: "Нет. PhoeCord неофициальный и не связан с Discord Inc., Vencord и Zed Industries, не одобрен и не поддерживается ими.",
        },
      ],
    },
    {
      id: "safety",
      title: "Безопасность и правила",
      items: [
        {
          q: "Могут ли меня забанить?",
          a: "Модификация клиента Discord нарушает Условия использования Discord, как Vencord и любой другой мод. Discord может ограничить, заблокировать или забанить аккаунт, который использует мод. Ставя PhoeCord, вы принимаете этот риск; команда не может вернуть забаненный аккаунт. Плагины, которые делают много действий сразу (массовое удаление, рассылка, вступление), повышают риск.",
        },
        {
          q: "PhoeCord собирает мои данные? Есть ли телеметрия?",
          a: "Нет телеметрии, нет аналитики, нет аккаунтов, разработчикам ничего не отправляется. Сам PhoeCord выходит в сеть в трёх случаях: проверяет свои обновления на GitHub (не чаще раза в час, можно отключить), ищет более новую сборку Discord Phoenix на серверах Discord, когда вы запускаете Phoenix, который поставил PhoeCord (Windows), и загружает каталог плагинов сообщества с GitHub, когда вы его открываете. Некоторые плагины, пока включены, обращаются к своему сервису (например, Translate или USRBG); он назван на странице плагина. TimezoneDB, пока включён с `lookUp` (по умолчанию), отправляет на `timezonedb.catvibers.me` Discord ID авторов сообщений и людей, чьё местное время вы спрашиваете; выключите `lookUp`, чтобы пользоваться только своим списком.",
        },
        {
          q: "Зачем он ставит сертификат?",
          a: "Чтобы читать API- и Gateway-трафик Discord на вашем компьютере, PhoeCord запускает локальный прокси и показывает клиенту сертификат от собственного локального центра сертификации (CA). Этот CA создаётся на вашей машине при первом запуске, никуда не уходит, уникален для вашей установки и ограничен ограничением имён X.509 доменами `discord.com`, `discordapp.com`, `discord.gg` и их поддоменами. Он не может подменить ваш банк или любой другой сайт. Убрать его можно в любой момент: `phoecord untrust`.",
        },
        {
          q: "Может ли PhoeCord прочитать мой пароль или токен?",
          a: "Пароль он не спрашивает никогда. Чтобы плагины могли вызывать API Discord так же, как клиент, PhoeCord хранит заголовок `Authorization` последнего запроса вашего клиента (по одному на каждый вошедший аккаунт) только в памяти: не на диске, не в логах и не отдаёт плагинам (плагины получают лишь ответ). Он сбрасывается через 30 минут без трафика клиента или когда Discord отвечает 401.",
        },
        {
          q: "Мой трафик расшифровывается?",
          a: "Только API- и Gateway-трафик Discord, на вашем компьютере, локальным прокси. Всё остальное (CDN, медиа, голос, другие сайты) идёт через обычный туннель, который PhoeCord не расшифровывает. Прокси принимает соединения только с `127.0.0.1`.",
        },
        {
          q: "Как убедиться, что файл настоящий?",
          a: "У каждого релиза есть файл `SHA256SUMS`, и он подписан одним из ключей релизов PhoeCord (minisign; начиная с 1.0.0 вторым). Сверьте хэш файла с ним и проверьте подпись командой `minisign -Vm SHA256SUMS -p update-key-2.pub` (`update-key.pub` для 0.10.4 и старше; оба лежат в `crates/phoecord-installer/` в репозитории). Скачивайте только с [phoecord.dev](/ru/download) или из [релизов GitHub](" + REPO + "/releases).",
        },
        {
          q: "Нашёл уязвимость или утечку. Что делать?",
          a: "Сообщите приватно, никогда не в публичном issue: напишите в личку `nandak070` в Discord, как описано в [SECURITY.md](" + REPO + "/blob/main/SECURITY.md).",
        },
      ],
    },
    {
      id: "install",
      title: "Установка и обновление",
      items: [
        {
          q: "Какие системы поддерживаются?",
          a: "Windows 10 и 11 (x64), macOS 13 Ventura и новее (только Apple Silicon; на Intel Mac с 0.10.1 сборка из исходников) и Linux x86_64 (`.deb` для Debian, Ubuntu, Mint; `.rpm` для Fedora, openSUSE). Для других дистрибутивов Linux есть архив с консольной утилитой. Экранная часть PhoeCord в Discord Phoenix работает на Windows, на Linux (с 1.0.0, Phoenix Stable) и на macOS с Apple Silicon (с 1.2.0, экранных плагинов там меньше).",
        },
        {
          q: "Какой файл скачать?",
          a: "Windows: `PhoeCord_<версия>_x64-setup.exe`. Mac с Apple Silicon (M1 и новее): `..._aarch64.dmg`. Intel Mac: установщика с 0.10.1 нет, [соберите из исходников](/ru/wiki#build). Debian, Ubuntu, Mint: `..._amd64.deb`. Fedora, openSUSE: `..._x86_64.rpm`. Архивы `phoecord-*` содержат консольную утилиту (в Linux рядом с ней загрузчик), без окна. Страница [Скачать](/ru/download) сама ведёт на нужный файл.",
        },
        {
          q: "Windows пишет «Система Windows защитила ваш компьютер». Это нормально?",
          a: "Да. У релизов нет сертификата издателя, поэтому SmartScreen предупреждает. Нажмите **Подробнее**, затем **Выполнить в любом случае**. Сначала сверьте файл с `SHA256SUMS`: `Get-FileHash .\\<файл> -Algorithm SHA256`.",
        },
        {
          q: "macOS блокирует приложение или пишет «повреждено».",
          a: "У PhoeCord нет сертификата разработчика Apple, поэтому при первом запуске macOS его блокирует. Откройте его один раз, нажмите **Готово**, затем «Системные настройки», «Конфиденциальность и безопасность», **Всё равно открыть** (в старой macOS: правая кнопка на приложении, **Открыть**, ещё раз **Открыть**). Если Discord Phoenix не виден в PhoeCord, разрешите PhoeCord «Полный доступ к диску» в «Конфиденциальности и безопасности» (после обновления до 1.5.10 или новее уберите его из этого списка и добавьте ещё раз). По шагам: [Установка и обновление](/ru/wiki#install). В крайнем случае выполните в Терминале `xattr -dr com.apple.quarantine /Applications/PhoeCord.app`.",
        },
        {
          q: "Антивирус ругается на `version.dll` (Защитник Windows: `Trojan:Win32/Posilod`).",
          a: "`version.dll` (в папке `loader` PhoeCord) это загрузчик PhoeCord, часть, которая работает внутри Discord Phoenix. Discord подгружает его вместо системного `version.dll`, и дальше он работает внутри процесса Discord; так же делают настоящие вирусы, поэтому облачная эвристика Microsoft (`!cl` в названии) помечает любой неподписанный файл с таким поведением. Если хэш файла совпадает с `SHA256SUMS`, это ложное срабатывание. Пока вендор его не снял: Безопасность Windows → Защита от вирусов и угроз → **Журнал защиты**, восстановите файл и добавьте `%LOCALAPPDATA%\\PhoeCord` в **Исключения**. Сообщите нам релиз и название детекта в [Discord](" + DC + "), чтобы файл отправили вендору. Если хэш не совпадает, не запускайте файл и сообщите приватно.",
        },
        {
          q: "Он обновляется сам?",
          a: "Да. Не чаще раза в час установленный PhoeCord проверяет на GitHub новый опубликованный релиз (в фоне окна PhoeCord и его прокси, и через несколько секунд после запуска Discord ярлыком), скачивает установщик и сверяет его с `SHA256SUMS` и подписью. Ставит его при следующем запуске Discord через ярлык PhoeCord, если другой Discord не открыт (в Windows на время установки виден маленький экран «Обновляем PhoeCord», потом Discord открывается уже на новой версии), или при запуске окна PhoeCord или его фонового прокси, или в фоне, когда Discord закрыт. В середине сессии он никогда не обновляется. Внутри Discord уведомление **PhoeCord <версия> готов** появляется через несколько секунд после загрузки и говорит, как получить обновление (перезапустите Discord, в Windows Ctrl+R: обновление ставится до старта клиента), а после обновления второе уведомление даёт ссылку на список изменений. Проверить сразу можно кнопкой **Проверить обновления** в настройках окна PhoeCord (1.0.4 и новее). Консольные архивы и сборки из исходников автоматически не обновляются.",
        },
        {
          q: "Как отключить автообновление?",
          a: "Выключите «Устанавливать обновления автоматически» в настройках окна или добавьте `[update] auto = false` в `config.toml`. `phoecord upgrade` по-прежнему проверяет по вашей просьбе.",
        },
        {
          q: "Как обновить вручную?",
          a: "Поставьте новый файл поверх старого: запустите новый установщик (он сохранит настройки), перетащите новое приложение в «Программы» или установите новый `.deb`/`.rpm`. Настройки, CA и плагины лежат в папке данных и остаются.",
        },
        {
          q: "Как удалить?",
          a: "Windows: «Параметры», «Установленные приложения», удалить PhoeCord. macOS и Linux: сначала нажмите **Удалить** в окне PhoeCord (или выполните `phoecord uninstall`), затем перенесите приложение в Корзину или выполните `sudo apt remove phoecord` / `sudo dnf remove phoecord`. Удаляются сертификат, автозапуск, ярлыки, логи PhoeCord и файлы, которые он добавил. Ваш `config.toml`, темы и пакеты плагинов остаются, пока вы их не удалите.",
        },
      ],
    },
    {
      id: "using",
      title: "Использование",
      items: [
        {
          q: "Как получить Discord Phoenix?",
          a: "Если Discord предлагает вам ранний доступ: откройте Discord, затем **Настройки → Phoenix → Switch to Phoenix**. Discord перезапустится в Phoenix. Дальше запускайте его ярлыком **Discord Phoenix (PhoeCord)** (меню «Пуск» или рабочий стол): PhoeCord загружается, только когда сам запускает Phoenix, а собственный ярлык Discord запускает Phoenix без него. Вернуться можно там же; это действует только на этом ПК. Нет страницы **Phoenix** в настройках? Откройте приложение PhoeCord, вкладку **Установка**, и нажмите **Установить Discord Phoenix** (Stable или выберите Canary). Оно скачает пакет самого Discord, сверит SHA-256, установит его и добавит ярлыки, которые открывают его через PhoeCord. Из терминала: `phoecord phoenix install`.",
        },
        {
          q: "Какие сборки Discord Phoenix поддерживаются?",
          a: "На Windows: **Stable " + STABLE + "** (по умолчанию; это и Phoenix раннего доступа от Discord, его открывают ярлыком **Discord Phoenix (PhoeCord)**); более старые " + list(STABLE_OLDER, "ru") + " тоже работают; и **Canary** " + list(CANARY, "ru") + ". На Linux: те же сборки Stable. На macOS (Apple Silicon): Stable " + list(MACOS, "ru") + ". Более новая сборка обычно работает сразу: PhoeCord сам находит свои хуки в коде Discord. Если не находит, Discord открывается без плагинов (gate-only) до обновления PhoeCord. Сборки Development не поддерживаются.",
        },
        {
          q: "Как запустить Discord с PhoeCord?",
          a: "Ярлыком **Discord Phoenix (PhoeCord)** (PhoeCord создаст его заново, если он пропал; чтобы ярлык на рабочем столе не возвращался, выключите **Держать ярлык на рабочем столе** в настройках окна PhoeCord: с 1.4.0 это учитывают обновления и установка Phoenix) или кнопкой **Открыть Discord** в окне PhoeCord. Из терминала: `phoecord launch --channel phoenix` (`--release stable|canary`, по умолчанию Stable; `--build latest` сначала скачает новейшую сборку). Обычный Discord запускается командой `phoecord launch --channel stable` (также `ptb`, `canary`). Если установлено несколько клиентов и `--channel` не указан, `launch` покажет список и остановится, а не будет угадывать.",
        },
        {
          q: "Что работает в Phoenix?",
          a: "Свой раздел PhoeCord в настройках Discord (**Плагины** с фильтрами как в Vencord, **Темы**, **Резервное копирование** и страницы плагинов, например Experiments, BetterSessions, ImplicitRelationships и QuestMaster), темы, пункты PhoeCord со своими иконками в меню сообщения, пользователя и канала, кнопки в поле ввода, уведомления, окна плагинов и много экранных плагинов: MessageLogger, PinDMs, PermissionsViewer, CallTimer, ShowConnections, ViewIcons и другие. Плюс все сетевые плагины. Статус каждого плагина есть в [списке плагинов](/ru/plugins).",
        },
        {
          q: "Что пока не работает?",
          a: "Некоторые плагины пока работают только на Windows, а у некоторых перенесены не все части: это сказано на странице плагина, а страница «Плагины» помечает часть, которая не работает на вашей сборке Discord. В меню сервера пункты PhoeCord собраны в одно подменю «PhoeCord». Клик по участнику в списке участников не открывает ни профиль, ни меню: это ошибка самого Phoenix (бывает и без плагинов PhoeCord), так что кликайте по автору сообщения или откройте ЛС. Более новый Canary может запускаться только с обходом, пока его не поддержат.",
        },
        {
          q: "Работает ли PhoeCord в Discord Phoenix на Linux?",
          a: "Да, с 1.0.0, в Discord Phoenix **Stable** (x86_64): " + list([STABLE, ...STABLE_OLDER], "ru") + ". Поставьте `.deb` или `.rpm`, откройте **PhoeCord** из меню приложений, нажмите **Установить PhoeCord** и запускайте Discord через пункт **Discord Phoenix (PhoeCord)**. Страницы настроек PhoeCord, пункты плагинов в контекстных меню, разделы профиля, окна плагинов, темы и большая часть плагинов в чате там работают (спасибо mKonic и VitzS7 за порт); всё идёт через прокси, так что сертификат должен быть доверенным (NSS `certutil`). В Linux нет работы внутри процесса, короны владельца, автоматического переключения режима стримера, CharacterCounter и того, что на странице плагина названо «только Windows». Самому Phoenix нужна `libxkbcommon-x11`.",
        },
        {
          q: "Как включать и выключать плагины?",
          a: "В Phoenix: в настройках самого Discord, раздел PhoeCord в конце боковой панели, страница **Плагины**. Везде: на вкладке **Плагины** окна PhoeCord или командами `phoecord enable <id>`, `phoecord disable <id>`, `phoecord toggle <id>`. По умолчанию включён только `no_track`, остальное выключено, пока вы не включите. Список: `phoecord plugins`.",
        },
        {
          q: "Что делают команды `/phoecord`?",
          a: "Многие плагины с «данными» отвечают в чате командой `/phoecord ...` (например, `/phoecord members`, `/phoecord tags`, `/phoecord sessions`). Ответ приходит локальным сообщением, которое видите только вы.",
        },
        {
          q: "Где мои настройки?",
          a: "В `config.toml` в папке данных PhoeCord, в настройках окна PhoeCord и, в Phoenix, в разделе PhoeCord в настройках Discord (PhoeCord, Плагины, Темы, Резервное копирование). `phoecord paths` покажет, где лежат конфиг, CA и плагины; логи лежат в той же папке данных.",
        },
        {
          q: "Можно перенести настройки Vencord?",
          a: "Да. Названия плагинов совпадают с Vencord, поэтому кнопка «Импорт из Vencord» на вкладке «Плагины» установщика (или `phoecord import-vencord`) включает ваши плагины и переносит их настройки. Темы Vencord конвертируются командой `phoecord theme import <theme.css>`; она же перечислит, что не перенеслось.",
        },
        {
          q: "После входа в Windows Discord открывается без PhoeCord.",
          a: "С версии 1.0 PhoeCord заменяет автозапуск Discord своим «Открывать Discord с PhoeCord при входе» (включено по умолчанию; переключатель в настройках приложения PhoeCord или `phoecord autostart discord on|off`). Если собственная настройка Discord «Open Discord» вернёт его запись, PhoeCord уберёт её при следующем запуске.",
        },
        {
          q: "Какие плагины есть?",
          a: "Каждый плагин Vencord, который имеет смысл в нативном клиенте, и дополнительные: сопоставлены по одному, со статусом. Смотрите [список плагинов](/ru/plugins) (с поиском, всегда собирается из репозитория).",
        },
        {
          q: "Почему плагин помечен «В планах» или «Частично»?",
          a: "Почти все плагины готовы. «Готов» работает уже сегодня, «Частично» работает не целиком (на странице плагина сказано, чего не хватает), «В планах» ещё не сделан. На карточке указан и релиз, с которым плагин вышел.",
        },
        {
          q: "Работает ли с VPN, zapret или за прокси?",
          a: "Да, с одной настройкой. Прокси PhoeCord сам подключается к Discord, мимо правил вашего VPN-приложения для отдельных программ. Укажите `upstream = \"socks5://127.0.0.1:1080\"` (или `http://host:port`) в `config.toml`, чтобы его соединения шли через тот же туннель, и проверьте `phoecord selftest`. Логин и пароль в адресе upstream не поддерживаются. Проверка обновлений `upstream` не использует.",
        },
        {
          q: "Работает ли вместе с другими модами?",
          a: "В Phoenix он может загрузить DLL другого мода рядом со своим загрузчиком: `phoecord launch --channel phoenix --also-inject <DLL>` (можно повторять) или `[phoenix] also_inject` в `config.toml`.",
        },
        {
          q: "Discord обновил Phoenix, и PhoeCord пропал. Что делать?",
          a: "Полностью закройте Discord (и в трее тоже) и запустите его ярлыком **Discord Phoenix (PhoeCord)**: он всегда запускает новейший Phoenix с PhoeCord. Если эта сборка ещё не поддерживается, Discord откроется только с обходом, без плагинов, до следующего обновления PhoeCord.",
        },
        {
          q: "Как получить новейший Phoenix?",
          a: "Phoenix раннего доступа обновляет сам Discord, а ярлык запускает уже новый. Phoenix, который поставил PhoeCord, сам следит за своим релизом: при каждом запуске ищет сборку новее, скачивает её в фоне (сверяя с SHA-256 от Discord) и берёт в следующий раз, когда она пройдёт проверку PhoeCord; до этого остаётся предыдущая. В приложении на вкладке **Установка**, в карточке **Сборка Discord**, выберите **Stable** или **Canary** и нажмите **Обновить до …**; из терминала: `phoecord launch --channel phoenix --release canary --build latest`.",
        },
        {
          q: "Что такое запуск только с обходом (gate-only)?",
          a: "Phoenix запускается без плагинов, без прокси и без хуков PhoeCord (в Phoenix, который поставил PhoeCord, остаётся только обход экрана доступа). PhoeCord делает это сам на сборке Discord, где не находит свои хуки (например, на более новом Canary), поэтому новая сборка всё равно открывается. В настройках приложения есть **Запуск только с обходом** (Автоматически, Всегда, Никогда); у `phoecord launch` есть `--gate-only` и `--full`.",
        },
        {
          q: "Куда пропал плагин или раздел?",
          a: "Некоторые убраны, потому что Phoenix делает это сам или они больше ничего не делали: плагин QuickDelete в 0.10.3 (удалять своё сообщение кликом умеет MessageClickActions), в 0.10.4 раздел «Activities» плагина BetterActivities в профиле (карточка профиля Phoenix сама показывает активность) и раздел MutualGroupDMs во всплывающем профиле (в полном профиле Phoenix есть своя вкладка «Mutual Groups»), а в 1.0.3 пятнадцать плагинов, которые владелец решил не держать: ServerInfo, FavoriteAnything (избранное есть в самом Discord), localDevBadges, NotificationVolume, VcNarrator, Questify, OpenInApp, BetterRoleContext, BetterFolders, CollapseChannels, BlurNSFW, FontChanger, IgnoreActivities, AutoDNDWhilePlaying и CustomIdle, вместе с их командами `/phoecord`. NotificationVolume вернулся в 1.4.4, BetterRoleContext в 1.5.6. CustomRPC в архиве: его нет в списке и включить нельзя, код сохранён. Кнопку Translate в поле ввода тоже убирали, с 1.5.8 она снова есть как настройка, по умолчанию выключенная (**Show a button in the chat bar**). Пункт в меню сообщения остался, и есть кнопка на панели сообщения самого Discord (в Windows с 1.4.4, на Linux с 1.5.8). Оставшиеся для них настройки в `config.toml` игнорируются.",
        },
        {
          q: "Где Эксперименты и Сеансы?",
          a: "Это страницы в разделе PhoeCord в настройках самого Discord; они есть, пока включён плагин Experiments или BetterSessions.",
        },
        {
          q: "Как скрыть кнопку плагина над полем ввода?",
          a: "В настройках Discord откройте страницу **Плагины** раздела PhoeCord и нажмите **Элементы интерфейса плагинов**: у каждой кнопки, которую плагины добавляют над полем ввода, там есть переключатель. С 1.4.4 у FakeDeafen и GameActivityToggle (его кнопка на панели аккаунта) кнопку можно скрыть и в их собственных настройках (`showButton`).",
        },
        {
          q: "MessageLogger: как получить красный текст и где история правок?",
          a: "Откройте страницу **Плагины** в настройках PhoeCord, настройки MessageLogger. **Удалённые сообщения** по умолчанию **Красный фон** (сообщение остаётся на месте под тусклой красной заливкой, как у Vencord); выберите **Красный текст**, чтобы красным был текст, или **Выкл.**, чтобы ничего не сохранять. **История правок** по умолчанию **За ссылкой «History»**; **Под сообщением** показывает прежние версии без клика, **Выкл.** их не хранит. (Вид как в Vencord, над текстом, есть только в `config.toml`: `editHistory = \"above\"` в `[plugins.message_logger]`; на нынешних сборках Discord у многих сообщений история всё равно будет снизу.) **Сворачивать удалённые** сворачивает удалённые. Эти настройки читаются при старте клиента, так что после изменения перезапустите Discord. Ваши удалённые сообщения тоже остаются, а сохранённое сообщение никогда не пингует.",
        },
        {
          q: "Как работают категории PinDMs?",
          a: "Нажмите правой кнопкой на ЛС: все пункты PinDMs собраны в одно подменю **Pin DMs ›** (до 15 категорий, плюс New category и Edit categories). Клик по заголовку категории сворачивает или раскрывает её: свёрнутая категория не оставляет пустоты, а при раскрытии её ЛС видны сразу.",
        },
        {
          q: "Обновляются ли темы сами?",
          a: "Встроенные темы (Default, High Contrast, Light, Midnight, с 1.3.9 ClearVision, system24 и четыре вкуса Catppuccin, с 1.4.1 Cyberpunk, с 1.4.4 Modern Glass и Modern Glass Light, а с 1.6.0 Dark Matter, Discord+ и NotAnotherAnimeTheme) с 1.0.5 да: если вышла новая версия и вы не правили файл, он заменяется при следующем запуске. Отредактированная вами тема остаётся как есть; чтобы получить новую, удалите `high-contrast.toml` или `light.toml` в папке тем. Новая встроенная тема (например, Cyberpunk) появляется на странице тем сама, если вы не удаляли её раньше. С 1.2.0 Midnight переносит и раскладку Midnight (скруглённые острова, маленькая панель пользователя, точки кнопок окна): выберите её в темах PhoeCord, а в Discord поставьте **Настройки → Внешний вид** на **Тёмную**.",
        },
        {
          q: "Работает ли PhoeCord в Discord Phoenix на macOS?",
          a: "Да, на Apple Silicon. Экранная часть работает там с 1.2.0 (Discord Phoenix Stable " + list(MACOS, "ru") + "): `phoecord launch --channel phoenix` или приложение `Discord <канал> (PhoeCord)` в `~/Applications`, которое создаёт установщик, запускает переподписанную копию Phoenix со страницей настроек PhoeCord, темами (с фоновой картинкой), пунктами плагинов в контекстных меню (с 1.3.0) и плагинами, найденными на arm64; плагины, ещё не перенесённые на Apple Silicon, там остаются выключены. Если Discord пишет «Build expired», включите **Не обращать внимания на срок годности сборки Discord** на странице PhoeCord в настройках Discord (по умолчанию выключено).",
        },
        {
          q: "Почему пункт плагина есть не у каждого сообщения?",
          a: "С 1.0.3 PhoeCord рисует пункт плагина в меню сообщения только там, где он подходит: Silent Delete у ваших сообщений, Image File Names, Search Image и Zoom image у сообщений с картинкой, Copy File Contents у сообщений с текстовым файлом, Picture in Picture у сообщений с видео, Download Attachments у сообщений с вложениями, Hide or Show Media у сообщений с вложениями, эмбедами, стикерами или компонентами, а Copy Emoji Markdown и Emoji... у сообщений с кастомным эмодзи. Silent Delete не показывается на чужом сообщении, даже если у вас есть право управлять сообщениями.",
        },
        {
          q: "Моя Nitro-тема цветов стала серой.",
          a: "Это ClientTheme. С цветом по умолчанию он перекрашивает Nitro-тему Discord в серый. Выключите ClientTheme на странице **Плагины** (если серый остался, перезапустите Discord), и тема вернётся.",
        },
        {
          q: "Я выбрал тему PhoeCord, и ничего не изменилось.",
          a: "Проверьте цветовую тему самого Discord в **Настройки → Внешний вид**. Цветовая тема Nitro (например, Midnight Blurple) рисует свои фоны поверх палитры PhoeCord, поэтому тема загружается, но почти не видна. Переключите Discord на **Тёмную** или **Светлую**. Когда PhoeCord это видит, он пишет об этом на своей странице «Темы».",
        },
        {
          q: "Эмодзи и GIF пишут, что выключены, пока включён Game Mode.",
          a: "Включите AlwaysAnimate и перезапустите Discord. Анимированные эмодзи, GIF, стикеры, иконки и баннеры серверов тогда двигаются независимо от ваших настроек, в том числе когда окно Discord не в фокусе, а Game Mode PhoeCord выключает внутри клиента. Настройки самого аккаунта не меняются: выключите плагин и перезапустите, и всё вернётся.",
        },
        {
          q: "Есть ли счётчик символов?",
          a: "Да: CharacterCounter (по умолчанию выключен) показывает тусклое «152/2000» в ряду кнопок над полем ввода (4000 с Nitro), жёлтое, оранжевое и красное по мере приближения к лимиту. Работает на Windows в Discord Phoenix Stable, в Linux и macOS его нет. Если он когда-нибудь глючит, запустите Discord с переменной окружения `PHOECORD_DRAFT_READER=off`.",
        },
        {
          q: "Баннеры USRBG не видны, или баннер не двигается.",
          a: "Обновите PhoeCord, проверьте, что USRBG включён, и после переключения перезапустите Discord. Анимированные (GIF) баннеры тоже двигаются.",
        },
        {
          q: "Есть ли портативная версия?",
          a: "Да, на Windows. У PhoeCord Portable (Discord Phoenix с PhoeCord в одной папке, без установщика и прав администратора) свой [репозиторий](https://github.com/Nanda070/phoecord-portable). Распакуйте архив куда угодно и запустите `PhoeCord Portable.exe`: при первом запуске он скачает PhoeCord и Discord Phoenix, сам обновляется и хранит ваши данные в своей папке `data`. Вне её только локальный сертификат: Windows один раз на компьютер попросит его разрешить. Если что-то зависло, он пишет `data\\phoecord\\portable.log`. Ссылка на архив есть на странице [Скачать](/ru/download).",
        },
        {
          q: "На каких языках он работает?",
          a: "Установщик, окно, страницы PhoeCord в Discord и плагины есть на английском, русском, польском (с 1.0.8), испанском (с 1.4.1) и турецком (с 1.5.6): берётся язык системы, поменять его можно в настройках. Ответы `/phoecord` у некоторых плагинов есть только на английском. Этот сайт, вместе с [инструкциями](/ru/guides), есть на английском, русском и турецком.",
        },
      ],
    },
    {
      id: "problems",
      title: "Что-то сломалось",
      items: [
        {
          q: "Discord вечно «подключается».",
          a: "Запущен ли прокси (`phoecord run`)? Свободен ли порт (`listen` в `config.toml`)? Если сообщение «address used by another program», порт занят другой программой: поменяйте `listen`. Запускайте Discord через `phoecord launch`, а не напрямую.",
        },
        {
          q: "Ошибки сертификата или TLS в клиенте.",
          a: "Локальному CA не доверяют. Выполните `phoecord trust` и перезапустите Discord. В Linux должна быть установлена утилита NSS `certutil`; у Flatpak и Snap свои базы NSS. Если Discord перезапускается по кругу или не заканчивает «Starting», обычно причина в этом.",
        },
        {
          q: "В браузере работает, в приложении нет.",
          a: "Приложение запущено без прокси. Полностью закройте Discord и запустите его через PhoeCord (`phoecord launch` или ярлык).",
        },
        {
          q: "Плагин ничего не делает.",
          a: "Плагины Gateway стартуют при переподключении Discord: перезапустите Discord кнопкой **Перезапустить Discord** на странице PhoeCord в настройках Discord (в Windows то же делает Ctrl+R). Поищите в логе `config not reloaded`: значит, в TOML ошибка. Убедитесь, что плагин включён в `phoecord plugins`.",
        },
        {
          q: "Плагины сломались после обновления Discord.",
          a: "Сначала запустите Discord ярлыком **Discord Phoenix (PhoeCord)**. Если Discord открылся без плагинов, новая сборка пока не поддерживается и запущена только с обходом: так и задумано, поддержку принесёт обновление PhoeCord. Сетевые плагины ломаются редко; `phoecord selftest` проверит REST и Gateway на настоящем Discord без входа в аккаунт.",
        },
        {
          q: "Discord открывается с экраном «No Access».",
          a: "Обновите PhoeCord (он обновляется сам, либо поставьте новый файл поверх старого) и запускайте Discord ярлыком **Discord Phoenix (PhoeCord)**. Если экран остался, пришлите `%LOCALAPPDATA%\\PhoeCord\\loader.log`.",
        },
        {
          q: "На новые сообщения нет ни уведомления, ни звука.",
          a: "В Windows на аккаунтах, которым сам Discord не открыл Phoenix, Discord придерживал эти уведомления. PhoeCord 1.4.4 их пропускает: обновите его и перезапустите Discord. Если их всё ещё нет, проверьте настройки уведомлений Discord, заглушённые каналы и режим «Не беспокоить», затем пришлите строку из `%LOCALAPPDATA%\\PhoeCord\\loader.log`, которая начинается с `message_alerts:`.",
        },
        {
          q: "Phoenix показывает «This app isn't available for your account».",
          a: "Phoenix запущен без PhoeCord. Закройте его и запустите из окна PhoeCord или ярлыком **Discord Phoenix (PhoeCord)** (собственный ярлык Discord запускает Phoenix без PhoeCord).",
        },
        {
          q: "Клиент падает при запуске с загрузчиком.",
          a: "Запустите его один раз командой `phoecord launch --channel phoenix --gate-only` и сообщите об ошибке, указав версию клиента и приложив `loader.log`: для этой сборки хук неверен.",
        },
        {
          q: "Обновление отклонено.",
          a: "Ничего не установлено, и так задумано: загрузка не совпала с `SHA256SUMS`, либо `SHA256SUMS` не подписан ни одним из ключей релизов PhoeCord. **PhoeCord 0.10.3 и старше** знают только первый ключ и не могут проверить релизы начиная с 1.0.0 (\"SHA256SUMS.minisig does not verify with PhoeCord's key\"): один раз поставьте последнюю версию вручную с [phoecord.dev](/ru/download), дальше обновления снова ставятся сами. Иначе выполните `phoecord upgrade` ещё раз; если снова отказ, сообщите приватно, указав релиз и имя файла.",
        },
        {
          q: "Где логи?",
          a: "Чтобы отправить логи с отчётом об ошибке, нажмите **Собрать логи** в окне PhoeCord (Windows и macOS): в zip в «Загрузках» лежат логи PhoeCord и, в Windows, самого Discord Phoenix, токены, куки, почты и телефоны скрыты. Вручную: `phoecord.log` и `launch.log` лежат в папке данных (её файлы покажет `phoecord paths`), а в Windows загрузчик пишет `%LOCALAPPDATA%\\PhoeCord\\loader.log`. Чтобы лог был подробнее, запустите `phoecord run` с переменной окружения `PHOECORD_LOG=phoecord=debug`. (`phoecord log` это другое: он показывает удалённые и изменённые сообщения, которые сохранил MessageLogger.) Не публикуйте логи с личными данными, не проверив их.",
        },
        {
          q: "Как сообщить об ошибке?",
          a: "Откройте [issue](" + REPO + "/issues) или спросите в [Discord](" + DC + "). Укажите, когда началось (UTC), ваш клиент Discord и его версию, версию PhoeCord, что видите и что пишет лог.",
        },
      ],
    },
    {
      id: "plugins",
      title: "Свои плагины",
      items: [
        {
          q: "Можно написать свой плагин?",
          a: "Да. Сторонние плагины это WASM-компоненты на Rust или TypeScript (подойдёт любой язык, который собирает компонент). Пересобирать PhoeCord не нужно: положите пакет в `plugins/<id>/` или выполните `phoecord install`. См. [вики](/ru/wiki#plugin-dev) и [руководство](" + REPO + "/tree/main/docs/plugins).",
        },
        {
          q: "Стабилен ли Plugin API?",
          a: "Plugin API v1 заморожен: плагин, собранный сегодня, продолжит загружаться во всех следующих 1.x. Дополнения делаются без поломки существующих плагинов.",
        },
        {
          q: "Безопасны ли сторонние плагины?",
          a: "WASM-плагины работают в песочнице без доступа к файлам, сети и процессу, только через API хоста и только с теми правами (`rights`), что перечислены в `plugin.toml` (по умолчанию никаких). Перед установкой вы видите, что просит плагин, и подтверждаете. У каждого события есть лимит времени и лимит памяти 32 МиБ. Нативные плагины имеют полные права: ставьте их только из источников, которым доверяете.",
        },
        {
          q: "Как портировать плагин Vencord?",
          a: "Портируйте его как встроенный плагин на Rust, адаптируя код с указанием авторства (оба проекта под GPL-3.0-or-later). Пошаговое руководство: [PORTING_PLUGINS.md](" + REPO + "/blob/main/docs/PORTING_PLUGINS.md).",
        },
        {
          q: "Как принять участие в разработке?",
          a: "Форк, ветка, pull request: см. [CONTRIBUTING.md](" + REPO + "/blob/main/CONTRIBUTING.md). Плагины, тесты, фикстуры, документация и исследования открыты для всех. Каждый pull request проверяет и вливает Nanda.",
        },
        {
          q: "Как добавить плагин в каталог?",
          a: "Упакуйте его, заполните `plugin.toml` и следуйте руководству по публикации в репозитории (`docs/plugins/publishing.md`, `catalog/README.md`). При проверке каталога смотрят на запрошенные права: просите минимум.",
        },
      ],
    },
  ],
  tr: [
    {
      id: "basics",
      title: "Temel bilgiler",
      items: [
        {
          q: "PhoeCord nedir?",
          a: "PhoeCord, Discord'un yerel masaüstü istemcisi (Project Phoenix, Rust ve GPUI ile yazılmış) için ücretsiz ve açık kaynaklı bir mod. Bugünkü Discord ile de çalışır. Vencord'un Electron istemcisinde yaptığı gibi eklenti ve tema ekler. Lisans: GPL-3.0-or-later.",
        },
        {
          q: "Discord Phoenix nedir?",
          a: "Phoenix, Discord'un yeni yerel masaüstü istemcisi: JavaScript uygulaması değil, Rust ile yazılıp derlenmiş bir program. Vencord bu yüzden onu değiştiremiyor, PhoeCord da bu yüzden Vencord'dan farklı çalışıyor.",
        },
        {
          q: "PhoeCord'un Vencord'dan farkı ne?",
          a: "Vencord, Electron'un içindeki JavaScript'i değiştirir. Phoenix'te değiştirilecek JavaScript yok, bu yüzden PhoeCord iki katmanda çalışır: Discord'un REST ve Gateway trafiğini değiştiren yerel bir **ağ** katmanı ve temalar, ayar sayfaları ve ekranda görünen eklentiler için istemcinin içinde çalışan küçük bir **arayüz** katmanı (yükleyici). Eklenti adları Vencord'dakilerle aynı, yani ayarların birebir içe aktarılır.",
        },
        {
          q: "Şu an kullandığım Discord (Electron) ile çalışır mı?",
          a: "Kısmen. Ağ katmanı normal Discord'da (Stable, PTB, Canary) çalışır ve 80'den fazla eklentiyi kapsar; bazılarını tamamen, bazılarının yalnızca veri kısmını (ekranda görünenlerle birlikte toplam 180 eklenti çalışıyor). PhoeCord'un ekrana çizdiği her şey (ayar sayfaları, temalar, menü girdileri, düğmeler, pencereler) için Windows veya Linux'ta Discord Phoenix gerekir (1.2.0'dan beri Apple Silicon işlemcili macOS'ta da olur). Electron istemcisinde PhoeCord yalnızca ağ katmanıyla çalışır.",
        },
        {
          q: "Ücretsiz mi?",
          a: "Evet, tamamen. Reklam, hesap, abonelik yok. Kod GPL-3.0-or-later lisanslı; eklenti SDK'sı ve eklenti sözleşmesi (`wit/`) MIT lisanslı.",
        },
        {
          q: "Kim yapıyor?",
          a: "PhoeCord'u, başında Nanda'nın olduğu Cheterin Group yapıyor, GitHub'dan katkıda bulunanlar da var. [Ekip](/tr/credits) sayfasına bak.",
        },
        {
          q: "Resmî mi? Discord veya Vencord ile bağlantısı var mı?",
          a: "Hayır. PhoeCord resmî değil. Discord Inc., Vencord ve Zed Industries ile bağlantısı yok; bu şirketler ve projeler onu onaylamıyor, desteklemiyor.",
        },
      ],
    },
    {
      id: "safety",
      title: "Güvenlik ve kurallar",
      items: [
        {
          q: "Kullandığım için banlanabilir miyim?",
          a: "Discord istemcisini değiştirmek, Vencord ve diğer tüm istemci modlarında olduğu gibi, Discord'un Hizmet Koşulları'na aykırıdır. Discord, mod kullanan bir hesabı kısıtlayabilir, askıya alabilir veya banlayabilir. PhoeCord'u kurarken bu riski kabul edersin; ekip, banlanan bir hesabı geri getiremez. Aynı anda çok sayıda işlem yapan eklentiler (toplu silme, toplu gönderme, toplu katılma) riski artırır.",
        },
        {
          q: "PhoeCord verilerimi topluyor mu? Telemetri var mı?",
          a: "Telemetri, analiz, hesap yok ve geliştiricilere hiçbir şey gönderilmez. PhoeCord'un kendisi internete üç şey için bağlanır: GitHub'daki güncelleme kontrolü (en fazla saatte bir, kapatabilirsin), PhoeCord'un kurduğu bir Phoenix'i başlattığında Discord sunucularındaki daha yeni bir Discord Phoenix sürümü (Windows) ve açtığında GitHub'daki topluluk eklentileri kataloğu. Bazı eklentiler açıkken kendi hizmetlerini kullanır (örneğin Translate veya USRBG); hangisi olduğu eklentinin sayfasında yazar. TimezoneDB, `lookUp` ayarı açıkken (varsayılan böyle), mesaj yazanların ve yerel saatini sorduğun kişilerin Discord kullanıcı ID'lerini `timezonedb.catvibers.me` adresine gönderir. Yalnızca kendi listeni kullanmak için `lookUp` ayarını kapat.",
        },
        {
          q: "Neden sertifika kuruyor?",
          a: "PhoeCord, Discord'un API ve Gateway trafiğini bilgisayarında okuyabilmek için yerel bir proxy çalıştırır ve istemciye kendi yerel sertifika yetkilisinden (CA) bir sertifika gösterir. Bu CA ilk çalıştırmada senin bilgisayarında oluşturulur, oradan hiç çıkmaz ve her kurulumda farklıdır. X.509 ad kısıtlaması sayesinde yalnızca `discord.com`, `discordapp.com`, `discord.gg` ve bunların alt alan adlarında geçerlidir. Bankanın veya başka bir sitenin yerine geçemez. İstediğin zaman `phoecord untrust` ile kaldırabilirsin.",
        },
        {
          q: "PhoeCord parolamı veya token'ımı okuyabilir mi?",
          a: "Parolanı hiçbir zaman sormaz. Eklentiler Discord API'sini istemcinin yaptığı gibi çağırabilsin diye PhoeCord, senin istemcinin son isteğindeki `Authorization` başlığını (giriş yapılmış her hesap için bir tane) yalnızca bellekte tutar: diske yazılmaz, günlüklere girmez, eklentilere verilmez (eklentiler yalnızca yanıtı alır). İstemciden 30 dakika trafik gelmezse veya Discord 401 yanıtı verirse silinir.",
        },
        {
          q: "Trafiğimin şifresi çözülüyor mu?",
          a: "Yalnızca Discord'un API ve Gateway trafiğinin, o da senin bilgisayarında, yerel proxy tarafından. Geri kalan her şey (CDN, medya, ses, diğer siteler) PhoeCord'un şifresini çözmediği düz bir tünelden geçer. Proxy yalnızca `127.0.0.1` adresinden gelen bağlantıları kabul eder.",
        },
        {
          q: "İndirdiğim dosyanın gerçek olduğunu nasıl anlarım?",
          a: "Her sürümün bir `SHA256SUMS` dosyası var ve bu dosya PhoeCord'un minisign sürüm anahtarlarından biriyle imzalanır (1.0.0'dan beri ikincisiyle). Dosyanın özetini (hash) `SHA256SUMS` ile karşılaştır, imzayı da `minisign -Vm SHA256SUMS -p update-key-2.pub` ile kontrol et (0.10.4 ve öncesi için `update-key.pub`; ikisi de depodaki `crates/phoecord-installer/` klasöründe). Yalnızca [phoecord.dev](/tr/download) veya [GitHub sürümleri](" + REPO + "/releases) üzerinden indir.",
        },
        {
          q: "Bir güvenlik açığı veya sızıntı buldum. Ne yapmalıyım?",
          a: "Herkese açık bir issue açma, özel olarak bildir: [SECURITY.md](" + REPO + "/blob/main/SECURITY.md) dosyasında anlatıldığı gibi Discord'da `nandak070` hesabına DM at.",
        },
      ],
    },
    {
      id: "install",
      title: "Kurulum ve güncelleme",
      items: [
        {
          q: "Hangi sistemler destekleniyor?",
          a: "Windows 10 ve 11 (x64), macOS 13 Ventura veya daha yenisi (yalnızca Apple Silicon; Intel işlemcili Mac'lerde 0.10.1'den beri kaynak koddan derlemek gerekiyor) ve Linux x86_64 (Debian, Ubuntu, Mint için `.deb`; Fedora, openSUSE için `.rpm`). Diğer Linux dağıtımlarında komut satırı arşivi kullanılabilir. PhoeCord'un Discord Phoenix'te ekranda görünen kısmı Windows'ta, Linux'ta (1.0.0'dan beri, Phoenix Stable) ve Apple Silicon işlemcili macOS'ta (1.2.0'dan beri, ekranda görünen daha az eklentiyle) çalışır.",
        },
        {
          q: "Hangi dosyayı indirmeliyim?",
          a: "Windows: `PhoeCord_<version>_x64-setup.exe`. Apple Silicon işlemcili Mac (M1 ve sonrası): `..._aarch64.dmg`. Intel işlemcili Mac: 0.10.1'den beri kurulum dosyası yok, [kaynak koddan derle](/tr/wiki#build). Debian, Ubuntu, Mint: `..._amd64.deb`. Fedora, openSUSE: `..._x86_64.rpm`. `phoecord-*` arşivleri penceresi olmayan komut satırı aracıdır (yanında Linux yükleyicisiyle). Doğru dosyanın bağlantısı [İndir](/tr/download) sayfasında.",
        },
        {
          q: "Windows \"Windows kişisel bilgisayarınızı korudu\" (\"Windows protected your PC\") diyor. Bu normal mi?",
          a: "Evet. Sürümlerde yayıncı sertifikası yok, bu yüzden SmartScreen uyarıyor. **Ek bilgi** (More info), ardından **Yine de çalıştır** (Run anyway) seçeneğine tıkla. Önce dosyayı `Get-FileHash .\\<file> -Algorithm SHA256` ile `SHA256SUMS` dosyasına göre kontrol et.",
        },
        {
          q: "macOS uygulamanın engellendiğini veya \"hasarlı\" olduğunu söylüyor.",
          a: "PhoeCord'un Apple geliştirici sertifikası yok, bu yüzden macOS onu ilk seferde engeller. Uygulamayı bir kez aç, **Bitti** düğmesine bas, sonra Sistem Ayarları'nda Gizlilik ve Güvenlik bölümüne gidip **Yine de Aç** düğmesine bas (eski macOS'ta: uygulamaya sağ tıkla, **Aç**, sonra yeniden **Aç**). Discord Phoenix PhoeCord'da listelenmiyorsa Gizlilik ve Güvenlik içindeki **Tam Disk Erişimi** bölümünde PhoeCord'a izin ver (1.5.10 veya daha yeni bir sürüme güncelledikten sonra onu bu listeden çıkarıp yeniden ekle). Adım adım: [Kurulum ve güncelleme](/tr/wiki#install). Son çare olarak Terminal'de `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` komutunu çalıştır.",
        },
        {
          q: "Antivirüsüm `version.dll` dosyasını zararlı sayıyor (Windows Defender: `Trojan:Win32/Posilod`).",
          a: "`version.dll` (PhoeCord'un `loader` klasöründe) PhoeCord'un yükleyicisi, yani Discord Phoenix'in içinde çalışan parçası. Discord, Windows'un kendi `version.dll` dosyası yerine onu yükler, o da Discord'un süreci içinde çalışır. Gerçek zararlı yazılımlar da aynı yöntemi kullandığı için Microsoft'un bulut tabanlı tahmini (addaki `!cl`) bunu yapan her imzasız dosyayı işaretler. Dosyanın özeti (hash) `SHA256SUMS` ile aynıysa bu yanlış bir alarmdır. Üretici düzeltene kadar: Windows Güvenliği → Virüs ve tehdit koruması → **Koruma geçmişi** (Protection history) bölümünden dosyayı geri yükle, sonra `%LOCALAPPDATA%\\PhoeCord` klasörünü **Dışlamalar** (Exclusions) listesine ekle. Üreticiye bildirebilmemiz için sürümü ve algılanan adı [Discord](" + DC + ") üzerinden bize yaz. Özet aynı değilse dosyayı çalıştırma ve bunu özel olarak bildir.",
        },
        {
          q: "Kendini günceller mi?",
          a: "Evet. Kurulu PhoeCord en fazla saatte bir GitHub'da yayımlanmış yeni bir sürüm arar (PhoeCord penceresi ve proxy'si arka planda çalışırken, bir de Discord kısayolla başladıktan birkaç saniye sonra), kurulum dosyasını indirir, `SHA256SUMS` ve imzasıyla kontrol eder. Güncellemeyi, hiçbir Discord açık değilken Discord'u PhoeCord'un kısayoluyla bir sonraki başlatışında (Windows'ta kurulum sürerken PhoeCord'un güncellendiğini söyleyen küçük bir pencere çıkar, sonra Discord yeni sürümle açılır), PhoeCord penceresi veya arka plandaki proxy'si başladığında ya da Discord kapandıktan sonra arka planda kurar. Sen Discord'u kullanırken asla güncellenmez. İndirme bittikten birkaç saniye sonra Discord'un içinde **PhoeCord <version> hazır** diyen bir not çıkar ve ne yapman gerektiğini yazar (Discord'u yeniden başlat, Windows'ta Ctrl+R: güncelleme istemci başlamadan kurulur). Güncellemeden sonra da yeniliklere bağlantı veren bir not görürsün. Hemen kontrol etmek için PhoeCord penceresindeki Ayarlar'da **Güncellemeleri kontrol et** düğmesine bas (1.0.4 ve sonrası). Komut satırı arşivleri ve kaynak koddan derlenen sürümler hiçbir zaman kendiliğinden güncellenmez.",
        },
        {
          q: "Otomatik güncellemeleri nasıl durdururum?",
          a: "Penceredeki Ayarlar'da \"Güncellemeleri otomatik kur\" seçeneğini kapat veya `config.toml` dosyasına `[update] auto = false` yaz. `phoecord upgrade`, sen istediğinde yine kontrol eder.",
        },
        {
          q: "Elle nasıl güncellerim?",
          a: "Yeni dosyayı eskisinin üzerine kur: yeni kurulum programını çalıştır (ayarların kalır), yeni uygulamayı Uygulamalar'a sürükle ya da yeni `.deb`/`.rpm` paketini kur. Ayarlar, CA ve eklentiler veri klasöründedir ve yerinde kalır.",
        },
        {
          q: "Nasıl kaldırırım?",
          a: "Windows: Ayarlar, Yüklü uygulamalar, PhoeCord'u kaldır. macOS ve Linux: önce PhoeCord penceresinde **Kaldır** düğmesine bas (veya `phoecord uninstall` çalıştır), sonra uygulamayı Çöp Sepeti'ne taşı ya da `sudo apt remove phoecord` / `sudo dnf remove phoecord` komutunu çalıştır. Sertifika, otomatik başlatma girdisi, kısayollar, PhoeCord'un günlükleri ve eklediği dosyalar silinir. `config.toml` dosyan, temaların ve eklenti paketlerin sen silene kadar kalır.",
        },
      ],
    },
    {
      id: "using",
      title: "Kullanım",
      items: [
        {
          q: "Discord Phoenix'i nasıl edinirim?",
          a: "Discord sana erken erişim sunuyorsa: Discord'u aç, sonra **Ayarlar → Phoenix → Switch to Phoenix**. Discord, Phoenix olarak yeniden başlar. Bundan sonra onu **Discord Phoenix (PhoeCord)** kısayoluyla başlat (Başlat menüsünde veya masaüstünde): PhoeCord yalnızca Phoenix'i kendisi başlattığında yüklenir, Discord'un kendi kısayolu Phoenix'i onsuz açar. Aynı yerden geri dönebilirsin; bu seçim yalnızca o bilgisayar için geçerli. Ayarlarında **Phoenix** sayfası yok mu? PhoeCord uygulamasını aç, **Kur** sekmesinde **Discord Phoenix Stable sürümünü kur** düğmesine bas (istersen Canary seç). PhoeCord, Discord'un kendi paketini indirir, SHA-256 değerini kontrol eder, kurar ve onu PhoeCord üzerinden açan kısayollar ekler. Terminalde: `phoecord phoenix install`.",
        },
        {
          q: "Hangi Discord Phoenix sürümleri destekleniyor?",
          a: "Windows'ta: **Stable " + STABLE + "** (varsayılan; Discord'un erken erişim Phoenix'i de bu, **Discord Phoenix (PhoeCord)** kısayoluyla açılır); daha eski " + list(STABLE_OLDER, "tr") + " da hâlâ çalışır; ayrıca **Canary** " + list(CANARY, "tr") + ". Linux'ta: aynı Stable sürümleri. macOS'ta (Apple Silicon): Stable " + list(MACOS, "tr") + ". Daha yeni bir sürüm genellikle hemen çalışır, çünkü PhoeCord hook'larını Discord'un kendi kodunda bulur. Bulamazsa Discord, PhoeCord güncellenene kadar eklentisiz açılır (gate-only). Development sürümleri desteklenmiyor.",
        },
        {
          q: "Discord'u PhoeCord ile nasıl başlatırım?",
          a: "**Discord Phoenix (PhoeCord)** kısayoluyla ya da PhoeCord penceresindeki **Discord uygulamasını aç** düğmesiyle. Kısayol silinirse PhoeCord onu yeniden oluşturur. Masaüstündeki geri gelmesin istiyorsan PhoeCord penceresindeki Ayarlar'da **Masaüstünde kısayol tut** seçeneğini kapat; 1.4.0'dan beri güncellemeler ve Phoenix kurulumları da buna uyar. Terminalde: `phoecord launch --channel phoenix` (`--release stable|canary`, varsayılan Stable; `--build latest` önce en yeni sürümü indirir). Normal Discord `phoecord launch --channel stable` ile başlar (`ptb` ve `canary` da olur). Birden fazla istemci kuruluysa ve `--channel` verilmemişse `launch` tahmin yürütmez, onları listeler ve durur.",
        },
        {
          q: "Phoenix'te neler çalışıyor?",
          a: "Bütün ağ eklentilerinin yanında: Discord ayarlarındaki PhoeCord bölümü (Vencord'un filtreleriyle **Eklentiler**, **Temalar**, **Yedekle ve geri yükle** ve Experiments, BetterSessions, ImplicitRelationships, QuestMaster gibi eklentilerin sayfaları), temalar, mesaj, kullanıcı ve kanal menülerinde PhoeCord'un kendi simgeli girdileri, mesaj kutusundaki düğmeler, bildirim balonları, eklenti pencereleri ve MessageLogger, PinDMs, PermissionsViewer, CallTimer, ShowConnections ve ViewIcons gibi ekranda görünen birçok eklenti. Her eklentinin durumu [eklenti listesinde](/tr/plugins).",
        },
        {
          q: "Henüz ne çalışmıyor?",
          a: "Bazı eklentiler şimdilik yalnızca Windows'ta çalışıyor, bazılarının da henüz taşınmamış kısımları var. Bu, eklentinin sayfasında yazar; Eklentiler sayfası da senin Discord sürümünde kapalı olan kısmı işaretler. Sunucu menüsünde PhoeCord'un girdileri tek bir \"PhoeCord\" alt menüsünde durur. Üye listesindeki bir satıra tıklamak ne profil ne de menü açar: bu Phoenix'in kendi sorunu (PhoeCord eklentileri olmadan da oluyor), onun yerine bir mesajın yazarına tıkla veya DM'yi aç. Daha yeni bir Canary, desteklenene kadar gate-only başlayabilir.",
        },
        {
          q: "PhoeCord, Linux'taki Discord Phoenix'te çalışır mı?",
          a: "Evet, 1.0.0'dan beri, Discord Phoenix **Stable** sürümünde (x86_64): " + list([STABLE, ...STABLE_OLDER], "tr") + ". `.deb` veya `.rpm` paketini kur, uygulama menüsünden **PhoeCord**'u aç, **PhoeCord'u kur** düğmesine bas ve Discord'u **Discord Phoenix (PhoeCord)** girdisiyle başlat. PhoeCord'un ayar sayfaları, sağ tık menülerindeki eklenti girdileri, profil bölümleri, eklenti pencereleri, temalar ve eklentilerin sohbetteki kısımlarının çoğu orada çalışır (taşıma işi için mKonic ve VitzS7'ye teşekkürler). Proxy üzerinden çalıştığı için sertifikaya güvenilmesi gerekir (NSS `certutil`). Linux'ta olmayanlar: süreç içi taşıma, sunucu sahibi tacı, yayıncı modunun kendiliğinden açılması, CharacterCounter ve eklentinin sayfasında yalnızca Windows (\"Windows only\") denenler. Phoenix'in kendisi için `libxkbcommon-x11` gerekir.",
        },
        {
          q: "Eklentileri nasıl açıp kapatırım?",
          a: "Phoenix'te: Discord'un kendi ayarlarında, kenar çubuğunun sonundaki PhoeCord bölümünde, **Eklentiler** sayfasında. Her yerde: PhoeCord penceresinin **Eklentiler** sekmesinde ya da `phoecord enable <id>`, `phoecord disable <id>` ve `phoecord toggle <id>` komutlarıyla. Varsayılan olarak yalnızca `no_track` açıktır, geri kalan her şey sen açana kadar kapalıdır. `phoecord plugins` hepsini listeler.",
        },
        {
          q: "`/phoecord` komutları ne işe yarar?",
          a: "Veriyle çalışan birçok eklenti sohbette bir `/phoecord ...` komutuna yanıt verir (örneğin `/phoecord members`, `/phoecord tags`, `/phoecord sessions`). Yanıt, yalnızca senin gördüğün yerel bir mesajdır.",
        },
        {
          q: "Ayarlarım nerede?",
          a: "PhoeCord'un veri klasöründeki `config.toml` dosyasında, PhoeCord penceresindeki Ayarlar'da ve Phoenix'te Discord ayarlarının PhoeCord bölümünde (PhoeCord, Eklentiler, Temalar, Yedekle ve geri yükle). `phoecord paths` yapılandırmanın, CA'nın ve eklentilerin yerini yazdırır; günlükler de aynı veri klasöründe.",
        },
        {
          q: "Vencord ayarlarımı taşıyabilir miyim?",
          a: "Evet. Eklenti adları Vencord'dakilerle aynı, bu yüzden Eklentiler sekmesindeki \"Vencord'dan içe aktar\" düğmesi (veya `phoecord import-vencord`) eklentilerini açar ve ayarlarını kopyalar. Vencord temaları `phoecord theme import <theme.css>` ile dönüştürülür; komut, aktarılamayanları da listeler.",
        },
        {
          q: "Windows'ta oturum açınca Discord PhoeCord olmadan açılıyor.",
          a: "PhoeCord, 1.0'dan beri Discord'un kendi otomatik başlatmasının yerine \"Oturum açınca Discord'u PhoeCord ile aç\" seçeneğini koyar (varsayılan olarak açık; PhoeCord uygulamasının Ayarlar'ında bir anahtar veya `phoecord autostart discord on|off`). Discord'un kendi \"Open Discord\" ayarı girdisini geri koyarsa PhoeCord bir sonraki başlayışında onu yine kaldırır.",
        },
        {
          q: "Hangi eklentiler var?",
          a: "Yerel bir istemcide anlamı olan bütün Vencord eklentileri ve birkaç fazlası, tek tek, durumlarıyla birlikte. [Eklenti listesine](/tr/plugins) bak (arama yapılabilir, her zaman depodan oluşturulur).",
        },
        {
          q: "Bir eklentide neden Planlandı veya Kısmen yazıyor?",
          a: "Eklentilerin neredeyse hepsi yapıldı. \"Hazır\" bugün çalışıyor demek, \"Kısmen\" bir kısmı çalışıyor demek (neyin eksik olduğu eklentinin sayfasında), \"Planlandı\" ise henüz yapılmadı demek. Kartta eklentinin hangi sürümle geldiği de yazar.",
        },
        {
          q: "VPN, zapret veya proxy ile kullanabilir miyim?",
          a: "Evet, tek bir ayarla. PhoeCord'un proxy'si Discord'a kendisi bağlanır, VPN uygulamandaki uygulama kurallarının dışında kalır. Bağlantılarını aynı tünelden göndermek için `config.toml` dosyasına `upstream = \"socks5://127.0.0.1:1080\"` (veya `http://host:port`) yaz, sonra `phoecord selftest` ile kontrol et. Bu adreste kullanıcı adı ve parola desteklenmiyor. Güncelleme kontrolü `upstream` ayarını kullanmaz.",
        },
        {
          q: "Diğer modlarla birlikte çalışır mı?",
          a: "Phoenix'te, kendi yükleyicisinin yanında başka bir modun DLL'ini de yükleyebilir: `phoecord launch --channel phoenix --also-inject <DLL>` (birden fazla kez yazılabilir) veya `config.toml` dosyasındaki `[phoenix] also_inject`.",
        },
        {
          q: "Discord, Phoenix'i güncelledi ve PhoeCord kayboldu. Ne yapmalıyım?",
          a: "Discord'u tamamen kapat (sistem tepsisinden de) ve **Discord Phoenix (PhoeCord)** kısayoluyla başlat: bu kısayol her zaman en yeni Phoenix'i PhoeCord ile başlatır. O sürüm henüz desteklenmiyorsa Discord, bir sonraki PhoeCord güncellemesine kadar gate-only, yani eklentisiz açılır.",
        },
        {
          q: "En yeni Phoenix'i nasıl alırım?",
          a: "Erken erişim Phoenix'ini Discord kendisi günceller, kısayol da yenisini başlatır. PhoeCord'un kurduğu Phoenix ise kendi sürüm kanalını kendiliğinden izler: her başlatmada daha yeni bir sürüm arar, onu arka planda indirir (Discord'un SHA-256 değeriyle kontrol ederek) ve PhoeCord'un kontrolünden geçince bir dahaki sefere kullanır; o zamana kadar öncekinde kalırsın. Uygulamada **Kur** sekmesindeki **Discord sürümü** kartında **Stable** veya **Canary** seç ve **… sürümüne güncelle** düğmesine bas; terminalde `phoecord launch --channel phoenix --release canary --build latest`.",
        },
        {
          q: "Gate-only ne demek?",
          a: "Phoenix'in eklentisiz, proxy'siz ve PhoeCord'un hook'ları olmadan başlaması demek (PhoeCord'un kurduğu bir Phoenix'te yalnızca erişim ekranını atlatma özelliği kalır). PhoeCord bunu, hook'larını bulamadığı bir Discord sürümünde (örneğin daha yeni bir Canary'de) kendisi yapar, böylece yeni sürüm yine de açılır. Uygulamanın Ayarlar'ında **Gate-only başlatma** var (Otomatik, Her zaman, Asla); `phoecord launch` da `--gate-only` ve `--full` seçeneklerini kabul eder.",
        },
        {
          q: "Bir eklenti veya bölüm neden kayboldu?",
          a: "Bazıları, Phoenix o işi kendisi yaptığı veya artık bir işe yaramadıkları için kaldırıldı: 0.10.3'te QuickDelete eklentisi (kendi mesajını tıklayarak silmek MessageClickActions'ın işi), 0.10.4'te BetterActivities'in profillerdeki \"Activities\" bölümü (etkinliği Phoenix'in profil kartı gösteriyor) ve MutualGroupDMs'in küçük profildeki bölümü (Phoenix'in tam profilinde kendi \"Mutual Groups\" sekmesi var), 1.0.3'te de proje sahibinin tutmak istemediği on beş eklenti: ServerInfo, FavoriteAnything (favoriler Discord'da zaten var), localDevBadges, NotificationVolume, VcNarrator, Questify, OpenInApp, BetterRoleContext, BetterFolders, CollapseChannels, BlurNSFW, FontChanger, IgnoreActivities, AutoDNDWhilePlaying ve CustomIdle, `/phoecord` komutlarıyla birlikte. NotificationVolume 1.4.4'te, BetterRoleContext 1.5.6'da geri geldi. CustomRPC arşivde: listelenmez ve açılamaz, kodu saklanıyor. Translate'in mesaj kutusundaki düğmesi de kaldırılmıştı; 1.5.8'den beri varsayılan olarak kapalı bir ayar olarak geri döndü (**Mesaj kutusunda düğme göster**). Mesaj menüsündeki girdisi duruyor, Discord'un kendi mesaj araç çubuğunda da bir düğmesi var (Windows'ta 1.4.4'ten, Linux'ta 1.5.8'den beri). Bu eklentilerden `config.toml` dosyasında kalan ayarlar yok sayılır.",
        },
        {
          q: "Experiments ve Sessions nerede?",
          a: "İkisi de Discord ayarlarının PhoeCord bölümünde birer sayfa: **Deneyler** ve **Oturumlar**. Experiments veya BetterSessions eklentisi açıkken listelenirler.",
        },
        {
          q: "Bir eklentinin mesaj kutusundaki düğmesini nasıl gizlerim?",
          a: "Discord ayarlarında PhoeCord'un **Eklentiler** sayfasını aç ve **Eklentilerin arayüz ögelerini yönet** düğmesine bas: eklentilerin mesaj kutusunun üzerine koyduğu her düğmenin orada bir anahtarı var. 1.4.4'ten beri FakeDeafen ve GameActivityToggle eklentilerinin (ikincisinin düğmesi hesap panelinde) kendi ayarlarında da düğmeyi gösterme seçeneği var (`showButton`).",
        },
        {
          q: "MessageLogger: kırmızı metni nasıl açarım, düzenleme geçmişi nerede?",
          a: "PhoeCord'un **Eklentiler** sayfasında MessageLogger'ın ayarlarını aç. **Silinen mesajlar** varsayılan olarak **Kırmızı arka plan** değerindedir (mesaj, Vencord'daki gibi soluk kırmızı bir zeminle yerinde kalır); kırmızı yazı için **Kırmızı metin**, hiç saklamamak için **Kapalı** seç. **Düzenleme geçmişi** varsayılan olarak **\"Geçmiş\" bağlantısının arkasında** durur; **Mesajın altında** önceki hâllerini tıklamadan gösterir, **Kapalı** ise hiç saklamaz. (Vencord'un metnin üstündeki görünümü yalnızca `config.toml` ile seçilir: `[plugins.message_logger]` altında `editHistory = \"above\"`; güncel Discord sürümlerinde birçok mesaj geçmişi yine altta gösterir.) **Silinen mesajları daralt** silinenleri katlar. Bunlar istemci başlarken okunur, yani değiştirdikten sonra Discord'u yeniden başlat. Kendi sildiğin mesajlar da kalır ve saklanan bir mesaj sana asla bildirim göndermez.",
        },
        {
          q: "PinDMs kategorileri nasıl çalışıyor?",
          a: "Bir DM'ye sağ tıkla: PinDMs'in bütün satırları tek bir **DM'leri sabitle ›** alt menüsünde (en fazla 15 kategori, bir de Yeni kategori ve Kategorileri düzenle). Bir kategoriyi daraltmak veya genişletmek için başlığına tıkla: daraltılan kategori boşluk bırakmaz, genişletince DM'leri hemen görünür.",
        },
        {
          q: "Temalar kendiliğinden güncellenir mi?",
          a: "PhoeCord ile gelen temalar 1.0.5'ten beri güncellenir (Default, High Contrast, Light, Midnight; 1.3.9'dan beri ClearVision, system24 ve dört Catppuccin çeşidi; 1.4.1'den beri Cyberpunk; 1.4.4'ten beri Modern Glass ve Modern Glass Light; 1.6.0'dan beri Dark Matter, Discord+ ve NotAnotherAnimeTheme): PhoeCord daha yeni bir hâliyle geldiyse ve dosyayı düzenlemediysen, tema bir sonraki başlatmada değiştirilir. Düzenlediğin tema olduğu gibi kalır; yenisini almak için temalar klasöründeki `high-contrast.toml` veya `light.toml` dosyasını sil. Yeni eklenen bir tema (örneğin Cyberpunk), daha önce silmediysen Temalar sayfasında kendiliğinden çıkar. 1.2.0'dan beri Midnight, Midnight'ın düzenini de getirir (yuvarlak köşeli adalar, küçük kullanıcı paneli, nokta biçiminde pencere düğmeleri): Discord'un **Ayarlar → Görünüm** sayfası **Koyu** iken onu PhoeCord'un Temalar sayfasından seç.",
        },
        {
          q: "PhoeCord, macOS'taki Discord Phoenix'te çalışır mı?",
          a: "Evet, Apple Silicon'da. Ekranda görünen kısım 1.2.0'dan beri orada çalışıyor (Discord Phoenix Stable " + list(MACOS, "tr") + "): `phoecord launch --channel phoenix` komutu veya kurulumun `~/Applications` klasörüne koyduğu `Discord <channel> (PhoeCord)` uygulaması, Phoenix'in yeniden imzalanmış bir kopyasını başlatır. İçinde PhoeCord'un ayar sayfası, temalar (arka plan resmiyle), 1.3.0'dan beri sağ tık menülerindeki eklenti girdileri ve arm64'te bulunan eklentiler var; Apple Silicon'a henüz taşınmayan eklentiler orada kapalı kalır. Discord \"Build expired\" diyorsa Discord ayarlarındaki PhoeCord sayfasında **Süresi dolmuş Discord sürümünü kullanmaya devam et** seçeneğini aç (varsayılan olarak kapalı).",
        },
        {
          q: "Bir eklentinin girdisi neden yalnızca bazı mesajlarda çıkıyor?",
          a: "PhoeCord 1.0.3'ten beri bir eklentinin girdisini mesaj menüsünde yalnızca işe yaradığı yerde gösterir: Sessizce sil kendi mesajlarında; Resim dosyası adları, Görseli ara ve Görseli yakınlaştır görsel içeren mesajlarda; Dosya içeriğini kopyala metin dosyası olan mesajlarda; Resim içinde resim video içeren mesajlarda; Ekleri indir ekli mesajlarda; Medyayı gizle veya göster ek, gömülü içerik, çıkartma veya bileşen içeren mesajlarda; Emoji markdown'ını kopyala ve Emoji... özel emoji içeren mesajlarda. Mesajları yönetme iznin olsa bile Sessizce sil başkasının mesajında çıkmaz.",
        },
        {
          q: "Nitro renk temam griye döndü.",
          a: "Bunu ClientTheme yapıyor. Varsayılan rengiyle Discord'un kendi Nitro renk temasını griye boyar. **Eklentiler** sayfasında ClientTheme'i kapat (gri kalırsa Discord'u yeniden başlat), teman geri gelir.",
        },
        {
          q: "Bir PhoeCord teması seçtim ama hiçbir şey değişmedi.",
          a: "**Ayarlar → Görünüm** sayfasında Discord'un kendi renk temasına bak. Bir Nitro renk teması (örneğin Midnight Blurple) PhoeCord'un renklerinin üzerine kendi arka planlarını çizer, yani tema yüklenir ama neredeyse hiç görünmez. Discord'u **Koyu** veya **Açık** temaya geçir. PhoeCord bunu fark ederse Temalar sayfasında söyler.",
        },
        {
          q: "Emojilerde ve GIF'lerde, Game Mode açıkken kapalı oldukları yazıyor.",
          a: "AlwaysAnimate eklentisini aç ve Discord'u yeniden başlat. O zaman hareketli emojiler, GIF'ler, çıkartmalar, sunucu simgeleri ve bannerlar, ayarların ne derse desin, Discord öndeki pencere değilken bile hareket eder ve PhoeCord istemcinin içinde Game Mode'u kapatır. Hesabının kendi ayarları değişmez: geri dönmek için eklentiyi kapat ve Discord'u yeniden başlat.",
        },
        {
          q: "Karakter sayacı var mı?",
          a: "Evet: CharacterCounter (varsayılan olarak kapalı) mesaj kutusunun düğme sırasında soluk bir \"152/2000\" gösterir (Nitro ile 4000); sınıra yaklaştıkça sarı, turuncu ve kırmızı olur. Windows'ta Discord Phoenix Stable'da çalışır, Linux ve macOS'ta yok. Bir sorun çıkarırsa Discord'u `PHOECORD_DRAFT_READER=off` ortam değişkeniyle başlat.",
        },
        {
          q: "USRBG bannerları yok veya bir banner hareket etmiyor.",
          a: "PhoeCord'u güncelle, USRBG eklentisinin açık olduğuna bak ve açtıktan sonra Discord'u yeniden başlat. Hareketli (GIF) bannerlar da oynar.",
        },
        {
          q: "Taşınabilir bir sürümü var mı?",
          a: "Evet, Windows'ta. PhoeCord Portable (Discord Phoenix ve PhoeCord tek klasörde, kurulum ve yönetici izni gerekmez) kendi [deposunda](https://github.com/Nanda070/phoecord-portable). İstediğin yere çıkar ve `PhoeCord Portable.exe` dosyasını çalıştır: ilk başlatmada PhoeCord'u ve Discord Phoenix'i indirir, kendini günceller ve verilerini `data` klasöründe tutar. Bunun dışında yalnızca yerel sertifika kalır: Windows her bilgisayarda bir kez izin ister. Bir şey takılırsa `data\\phoecord\\portable.log` dosyasına yazar. Zip dosyasının bağlantısı [İndir](/tr/download) sayfasında.",
        },
        {
          q: "Hangi dillerde kullanabilirim?",
          a: "Kurulum programı, pencere, PhoeCord'un Discord'daki sayfaları ve eklentiler İngilizce, Rusça, Lehçe (1.0.8'den beri), İspanyolca (1.4.1'den beri) ve Türkçe (1.5.6'dan beri). Sistemin dili seçilir, ayarlardan değiştirebilirsin. Bazı eklentilerin `/phoecord` yanıtları yalnızca İngilizce. Bu site, [rehberler](/tr/guides) dâhil İngilizce, Rusça ve Türkçe.",
        },
      ],
    },
    {
      id: "problems",
      title: "Bir şey bozuldu",
      items: [
        {
          q: "Discord durmadan \"bağlanıyor\" diyor.",
          a: "Proxy çalışıyor mu (`phoecord run`)? Port boş mu (`config.toml` içindeki `listen`)? Mesaj adresi başka bir programın kullandığını söylüyorsa portu başka bir şey tutuyor: `listen` değerini değiştir. Discord'u doğrudan değil, `phoecord launch` ile başlat.",
        },
        {
          q: "İstemcide sertifika veya TLS hataları var.",
          a: "Yerel CA'ya güvenilmiyor. `phoecord trust` komutunu çalıştır ve Discord'u yeniden başlat. Linux'ta NSS `certutil` aracı kurulu olmalı; Flatpak ve Snap'in kendi NSS veritabanları var. Discord sürekli yeniden başlıyorsa veya \"Starting\" ekranından çıkamıyorsa neden genellikle budur.",
        },
        {
          q: "Tarayıcıda çalışıyor ama uygulamada çalışmıyor.",
          a: "Uygulama proxy olmadan başlatılmış. Discord'dan tamamen çık ve onu PhoeCord üzerinden başlat (`phoecord launch` veya kısayol).",
        },
        {
          q: "Bir eklenti hiçbir şey yapmıyor.",
          a: "Gateway eklentileri Discord yeniden bağlanınca çalışmaya başlar: Discord ayarlarındaki PhoeCord sayfasında **Discord'u yeniden başlat** düğmesine bas (Windows'ta Ctrl+R de aynı işi yapar). Günlükte `config not reloaded` satırını ara: TOML dosyasında hata var demektir. `phoecord plugins` ile eklentinin açık olduğunu kontrol et.",
        },
        {
          q: "Discord güncellemesinden sonra eklentiler bozuldu.",
          a: "Önce Discord'u **Discord Phoenix (PhoeCord)** kısayoluyla başlat. Discord eklentisiz açılıyorsa yeni sürüm henüz desteklenmiyor ve gate-only başlamış demektir: bu beklenen bir durum, desteği bir PhoeCord güncellemesi getirir. Ağ eklentileri nadiren bozulur; `phoecord selftest`, REST ve Gateway'i giriş yapmadan gerçek Discord'a karşı dener.",
        },
        {
          q: "Discord \"No Access\" ekranıyla açılıyor.",
          a: "PhoeCord'u güncelle (kendini günceller, istersen yeni dosyayı eskisinin üzerine kur) ve Discord'u **Discord Phoenix (PhoeCord)** kısayoluyla başlat. Ekran yine çıkıyorsa `%LOCALAPPDATA%\\PhoeCord\\loader.log` dosyasını gönder.",
        },
        {
          q: "Yeni mesajlarda bildirim de ses de gelmiyor.",
          a: "Windows'ta, Discord'un kendisinin henüz Phoenix'e almadığı hesaplarda Discord bu bildirimleri tutuyordu. PhoeCord 1.4.4 onları geçiriyor: güncelle ve Discord'u yeniden başlat. Hâlâ gelmiyorsa Discord'un bildirim ayarlarına, susturduklarına ve Rahatsız Etmeyin durumuna bak, sonra `%LOCALAPPDATA%\\PhoeCord\\loader.log` dosyasının `message_alerts:` ile başlayan satırını gönder.",
        },
        {
          q: "Phoenix \"This app isn't available for your account\" diyor.",
          a: "Phoenix, PhoeCord olmadan başlatılmış. Kapat ve PhoeCord penceresinden veya **Discord Phoenix (PhoeCord)** kısayoluyla başlat (Discord'un kendi kısayolu Phoenix'i PhoeCord olmadan açar).",
        },
        {
          q: "Yükleyici kuruluyken istemci açılışta çöküyor.",
          a: "Onu bir kez `phoecord launch --channel phoenix --gate-only` ile başlat, istemci sürümünü ve `loader.log` dosyasını ekleyerek hatayı bildir: bir hook o sürüme uymuyor.",
        },
        {
          q: "Bir güncelleme reddedildi.",
          a: "Hiçbir şey kurulmadı ve böyle olması gerekiyor: indirilen dosya `SHA256SUMS` ile eşleşmedi ya da `SHA256SUMS` PhoeCord'un sürüm anahtarlarından biriyle imzalanmamıştı. **PhoeCord 0.10.3 ve öncesi** yalnızca ilk anahtarı tanır ve 1.0.0'dan sonraki sürümleri doğrulayamaz (\"SHA256SUMS.minisig does not verify with PhoeCord's key\"): en son sürümü bir kez [phoecord.dev](/tr/download) üzerinden elle kur, ondan sonra güncellemeler kendiliğinden kurulur. Başka durumlarda `phoecord upgrade` komutunu yeniden çalıştır; yine olmazsa sürümü ve dosya adını yazarak özel olarak bildir.",
        },
        {
          q: "Günlükleri nerede bulurum?",
          a: "Hata bildirimine günlük eklemek için PhoeCord penceresinde **Günlükleri topla** düğmesine bas (Windows ve macOS): İndirilenler klasöründeki zip dosyasında PhoeCord'un günlükleri, Windows'ta ayrıca Discord Phoenix'in kendi günlükleri olur; token'lar, çerezler, e-postalar ve telefon numaraları gizlenir. Elle: `phoecord.log` ve `launch.log` veri klasöründe (`phoecord paths` dosyaların yerini yazdırır), Windows'ta yükleyici `%LOCALAPPDATA%\\PhoeCord\\loader.log` dosyasına yazar. Daha fazla ayrıntı için `phoecord run` komutunu `PHOECORD_LOG=phoecord=debug` ortam değişkeniyle çalıştır. (`phoecord log` başka bir şey: MessageLogger'ın sakladığı silinen ve düzenlenen mesajları listeler.) Kişisel veri içeren günlükleri önce kontrol etmeden asla paylaşma.",
        },
        {
          q: "Hatayı nasıl bildiririm?",
          a: "Bir [issue](" + REPO + "/issues) aç veya [Discord](" + DC + ") sunucumuzda sor. Ne zaman başladığını (UTC), Discord istemcini ve sürümünü, PhoeCord sürümünü, ne gördüğünü ve günlükte ne yazdığını belirt.",
        },
      ],
    },
    {
      id: "plugins",
      title: "Eklenti yazmak",
      items: [
        {
          q: "Kendi eklentimi yazabilir miyim?",
          a: "Evet. Üçüncü taraf eklentiler Rust veya TypeScript ile yazılan WASM bileşenleridir (bileşen üretebilen her dil olur). PhoeCord'u yeniden derlemen gerekmez: paketi `plugins/<id>/` klasörüne koy veya `phoecord install` çalıştır. [Wiki'ye](/tr/wiki#plugin-dev) ve [eklenti rehberine](" + REPO + "/tree/main/docs/plugins) bak.",
        },
        {
          q: "Plugin API kararlı mı?",
          a: "Plugin API v1 donduruldu: bugün derlenen bir eklenti sonraki bütün 1.x PhoeCord sürümlerinde yüklenir. Eklemeler, var olan eklentileri bozmadan yapılır.",
        },
        {
          q: "Üçüncü taraf eklentiler güvenli mi?",
          a: "WASM eklentileri korumalı bir alanda çalışır: dosyalara, ağa ve süreçlere erişemezler, yalnızca PhoeCord'un sunduğu API'yi ve `plugin.toml` dosyalarındaki `rights` listesinde yazan izinleri kullanırlar (varsayılan olarak hiçbiri). Eklentinin ne istediğini görür ve kurmadan önce onaylarsın. Her olay için bir süre sınırı ve 32 MiB bellek sınırı var. Yerel (native) eklentiler ise tam yetkiyle çalışır: onları yalnızca güvendiğin kaynaklardan kur.",
        },
        {
          q: "Bir Vencord eklentisini nasıl taşırım?",
          a: "Onu yerleşik bir Rust eklentisi olarak taşı, kodu kaynağını belirterek uyarla (iki proje de GPL-3.0-or-later). Adım adım rehber: [PORTING_PLUGINS.md](" + REPO + "/blob/main/docs/PORTING_PLUGINS.md).",
        },
        {
          q: "Nasıl katkıda bulunurum?",
          a: "Depoyu fork'la, bir dal aç, pull request gönder: [CONTRIBUTING.md](" + REPO + "/blob/main/CONTRIBUTING.md) dosyasına bak. Eklentiler, testler, test verileri, belgeler ve araştırma herkese açık. Her pull request'i Nanda inceler ve birleştirir.",
        },
        {
          q: "Eklentimi kataloğa nasıl ekletirim?",
          a: "Onu paketle, `plugin.toml` dosyasını doldur ve depodaki yayımlama rehberini izle (`docs/plugins/publishing.md`, `catalog/README.md`). Katalog incelemesinde istediğin izinlere bakılır: en azını iste.",
        },
      ],
    },
  ],
};
