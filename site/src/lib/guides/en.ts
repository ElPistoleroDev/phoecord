import type { Guide } from "./types.ts";
import { MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";

const DC = "https://discord.gg/dV3pVd2aDY";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

export const en: Guide[] = [
  {
    slug: "vencord-for-discord-phoenix",
    title: "Vencord for Discord Phoenix",
    description: "Vencord cannot run in Discord Phoenix. How to move your plugins, their settings and your themes to PhoeCord, and which Vencord plugins work there.",
    lead: "Vencord itself does not run in Phoenix. Here is how to take your plugins, their settings and your themes with you, and what you will miss.",
    sections: [
      {
        title: "Why Vencord does not work in Phoenix",
        blocks: [
          { p: "Vencord changes the JavaScript of the ordinary Discord app. Phoenix is a compiled Rust program and has no JavaScript to change, so there is nothing for Vencord to hook into." },
          { p: "PhoeCord is a separate, free mod made for Phoenix. Its plugins are written anew but keep Vencord's names, and most settings keep their names too. That is what makes the move short. It is not made by Vencord's team." },
        ],
      },
      {
        title: "Move your plugins and settings",
        howto: true,
        blocks: [
          { ol: [
            "[Download PhoeCord](/download), install it and open its window.",
            "On the **{gui-tab-install}** tab press **{gui-install-action}**. No Phoenix on your PC yet? See [how to get Discord Phoenix](/guides/get-discord-phoenix).",
            "Go to the **{gui-tab-plugins}** tab and press **{gui-plugins-vencord}**. PhoeCord finds the settings of Vencord, Vesktop or Equicord by itself. If it does not, press **{gui-vencord-pick}** and pick the file.",
            "Read the result. PhoeCord lists the plugins it turned on and the ones it does not have.",
            `Close Discord completely, also in the tray, and open it with the ${SHORTCUT} shortcut. Some plugins only start after this restart.`,
          ] },
          { p: "Only plugins that were on in Vencord are turned on. A setting is copied when PhoeCord's plugin has one of the same name and type. Your Vencord stays as it was." },
          { p: "In a terminal the same is `phoecord import-vencord`, with `--path` if you want to name the `settings.json` yourself." },
        ],
      },
      {
        title: "Move your theme",
        howto: true,
        blocks: [
          { ol: [
            `Open Discord with the ${SHORTCUT} shortcut and go to Discord's settings.`,
            "At the end of the list on the left find PhoeCord's section and open **{phoenix-sidebar-themes}**.",
            "Press **{phoenix-themes-import}** and pick the theme's `.css` file.",
            "Click the theme in the list. In **Settings → Appearance** Discord itself should be on Dark or Light: a Nitro colour theme paints over PhoeCord's.",
          ] },
          { p: "Only the colours come over. Layout, fonts and other CSS rules do not, because Phoenix is not a web page. Midnight, system24, ClearVision and the four Catppuccin flavours are already in the list, so you do not have to import those." },
        ],
      },
      {
        title: "Well-known Vencord plugins and their state here",
        blocks: [
          { p: "A short list. All of them, with their settings, are on the [plugins page](/plugins)." },
          { plugins: [
            { name: "MessageLogger", note: "No separate edit history window" },
            { name: "FakeNitro", note: "Others see a link or a picture. Stream quality: Windows" },
            { name: "PinDMs", note: "With categories" },
            { name: "SpotifyControls" },
            { name: "PlatformIndicators" },
            { name: "Translate", note: "Text goes to Google Translate" },
            { name: "SilentTyping" },
            { name: "NoTrack", note: "The only plugin that is on from the start" },
            { name: "ClearURLs" },
            { name: "PermissionsViewer" },
            { name: "ViewIcons" },
            { name: "ImageZoom", note: "On Linux: a separate zoom window" },
            { name: "CallTimer", note: "Times of other people: Windows only" },
            { name: "VolumeBooster", note: "Above 200%: Windows only" },
            { name: "ShowHiddenThings", note: "Timeouts and paused invites; the mod view is not there" },
            { name: "TypingIndicator" },
            { name: "WhoReacted", note: "No super reactions" },
            { name: "RoleColorEverywhere", note: "Not in polls and reactor lists" },
            { name: "CharacterCounter", note: "Windows only" },
            { name: "VoiceMessages", note: "`/phoecord voicemessage`; a chat bar button since 1.6.0 (Windows)" },
            { name: "RelationshipNotifier" },
            { name: "ReadAllNotificationsButton" },
          ] },
        ],
      },
      {
        title: "What you will not find",
        blocks: [
          { ul: [
            "BetterFolders, BlurNSFW, CustomIdle, IgnoreActivities, OpenInApp and VcNarrator are not in PhoeCord. CustomRPC cannot be switched on.",
            "Vencord's CSS snippets do not work: there is no web page to style. PhoeCord has a Quick CSS of its own since 1.6.0, with [rules for Phoenix](/wiki/themes#quick-css).",
            "Plugins for the browser's developer tools and fixes for the web app have nothing to do in Phoenix.",
            "On a Mac fewer on-screen plugins work than on Windows and Linux. See [Discord Phoenix on a Mac](/guides/discord-phoenix-mac).",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Can I keep Vencord in my old Discord?", a: "Yes. PhoeCord does not touch Vencord's files, and Phoenix is kept beside the ordinary Discord." },
      { q: "Does PhoeCord work in the ordinary Discord too?", a: "Partly. There it runs the plugins that work on Discord's traffic, such as ClearURLs and SilentTyping. Themes, settings pages and buttons need Phoenix." },
      { q: "Do Vencord userplugins work?", a: "No, a userplugin's TypeScript code cannot run in Phoenix. PhoeCord has its own format for plugins by other authors: see [writing a plugin](/wiki/plugin-dev)." },
    ],
  },
  {
    slug: "get-discord-phoenix",
    title: "How to get Discord Phoenix",
    description: "Two ways to get Discord Phoenix: the switch in Discord's settings if you have early access, or an install through PhoeCord if there is no Phoenix page.",
    lead: "Phoenix is Discord's new native desktop client. If Discord offers it to you, one switch is enough. If not, PhoeCord can install it on Windows and Linux.",
    sections: [
      {
        title: "You have early access",
        howto: true,
        blocks: [
          { ol: [
            "Open Discord and go to **User Settings → Phoenix**.",
            "Press **Switch to Phoenix**. Discord restarts as Phoenix.",
          ] },
          { p: "You can switch back on the same page. The switch counts for this PC only. Discord updates this Phoenix itself." },
          { p: `If you want plugins and themes in it, [install PhoeCord](/download) and from then on open Discord with the ${SHORTCUT} shortcut. Discord's own shortcut starts Phoenix without PhoeCord.` },
        ],
      },
      {
        title: "There is no Phoenix page in your settings",
        howto: true,
        blocks: [
          { p: "This works on Windows 10 and 11 (x64) and on Linux (x86_64)." },
          { ol: [
            "[Download PhoeCord](/download), install it and open its window.",
            "On the **{gui-tab-install}** tab find the card **{gui-phoenix-install-title}**.",
            "Leave the release on **{gui-dbuild-channel-stable}** and press **{gui-phoenix-install-action|Stable}**. PhoeCord downloads Discord's own package from Discord and checks its SHA-256.",
            "Press **{gui-install-action}** if you have not done so before. Your system may ask you to confirm PhoeCord's local certificate.",
            `Open Discord with the ${SHORTCUT} shortcut and sign in.`,
          ] },
          { p: "In a terminal: `phoecord phoenix install`. Add `--release canary` for Canary." },
        ],
      },
      {
        title: "On a Mac",
        blocks: [
          { p: "PhoeCord does not install Phoenix on a Mac. You need early access from Discord. After that PhoeCord works in it on Macs with Apple Silicon: see [Discord Phoenix on a Mac](/guides/discord-phoenix-mac)." },
        ],
      },
      {
        title: "Stable or Canary",
        blocks: [
          { p: `Take Stable. Checked with this release of PhoeCord: Stable ${STABLE}. Canary gets changes earlier and breaks more often. Every supported build is listed in the [requirements](/wiki/start#requirements).` },
          { p: "On Windows, when PhoeCord does not know a new build yet, Discord still opens, but without plugins until PhoeCord is updated." },
        ],
      },
    ],
    questions: [
      { q: "Does Phoenix replace my old Discord?", a: "No. It is kept beside it, and you can go on using the old one." },
      { q: "Discord says \"This app isn't available for your account\".", a: `Phoenix was started without PhoeCord. Close it and open it with the ${SHORTCUT} shortcut or from the PhoeCord window.` },
      { q: "Discord says \"Build expired\".", a: "Discord stops a build 14 days after it was made. Update it: on the **{gui-tab-install}** tab, card **{gui-dbuild-title}**. If there is no newer one, turn on **{phoenix-pc-no-expiry}** on PhoeCord's page in Discord's settings. Discord may still refuse a very old build." },
      { q: "Can I try it without installing anything?", a: "On Windows, yes. [PhoeCord Portable](/download#portable) is one folder with Phoenix and PhoeCord. Only PhoeCord's local certificate is kept outside that folder." },
    ],
  },
  {
    slug: "betterdiscord-on-discord-phoenix",
    title: "BetterDiscord plugins and themes on Discord Phoenix",
    description: "BetterDiscord plugins do not run in Discord Phoenix. A table of what replaces the popular ones in PhoeCord, what has no replacement, and how to import a theme.",
    lead: "BetterDiscord's plugin files do not run in Phoenix. Many of the popular ones have a PhoeCord plugin that does the same job, and themes can bring their colours.",
    sections: [
      {
        title: "What happens to .plugin.js and .theme.css files",
        blocks: [
          { ul: [
            "A `.plugin.js` file is JavaScript for the ordinary Discord app. Phoenix has no JavaScript inside, so the file cannot run there, with PhoeCord or without it.",
            "A `.theme.css` file can be imported. Its colours come over, the rest of the CSS does not.",
            "There is no import of BetterDiscord's plugin list or settings. You turn the plugins on by hand.",
          ] },
        ],
      },
      {
        title: "Which PhoeCord plugin does the same",
        blocks: [
          { p: "The left column is from the plugin list on betterdiscord.app, read on 25 December 2026. These are different plugins by different authors, so details differ." },
          { matches: [
            { theirs: "CallTimeCounter", ours: ["CallTimer"] },
            { theirs: "Translator", ours: ["Translate"], note: "Uses Google Translate" },
            { theirs: "SpotifyControls", ours: ["SpotifyControls"] },
            { theirs: "GameActivityToggle", ours: ["GameActivityToggle"] },
            { theirs: "ReadAllNotificationsButton", ours: ["ReadAllNotificationsButton"] },
            { theirs: "BetterVolume", ours: ["VolumeBooster"], note: "Above 200% with the slider, Windows only" },
            { theirs: "InvisibleTyping", ours: ["SilentTyping"] },
            { theirs: "ImageUtilities", ours: ["ImageZoom", "ReverseImageSearch"], note: "Two plugins, zoom and search only" },
            { theirs: "PermissionsViewer", ours: ["PermissionsViewer"] },
            { theirs: "NotificationSounds", ours: ["CustomSounds"], note: "Windows only" },
            { theirs: "DoNotTrack", ours: ["NoTrack"], note: "On from the start" },
            { theirs: "ShowConnections", ours: ["ShowConnections"] },
            { theirs: "EditUsers", ours: ["EditUsers"], note: "Colour and pictures: Windows only" },
            { theirs: "QuickMention", ours: ["QuickMention"], note: "In the message's menu, not on the bar" },
            { theirs: "PlatformIndicators", ours: ["PlatformIndicators"] },
            { theirs: "CharCounter", ours: ["CharacterCounter"], note: "Windows only" },
            { theirs: "PinDMs", ours: ["PinDMs"] },
            { theirs: "CustomStatusPresets", ours: ["StatusPresets"] },
            { theirs: "ViewProfilePicture", ours: ["ViewIcons"] },
            { theirs: "RevealAllSpoilers", ours: ["RevealAllSpoilers"], note: "From the menu, not with Ctrl and a click" },
            { theirs: "FreeEmojis", ours: ["FakeNitro"] },
            { theirs: "SplitLargeMessages", ours: ["SplitLargeMessages"], note: "Since 1.6.0" },
            { theirs: "BetterFriendList", ours: ["BetterFriendList"], note: "Since 1.6.0" },
            { theirs: "BetterFormattingRedux", ours: ["FormattingBar"], note: "Fewer buttons, since 1.6.0" },
            { theirs: "CollapsibleUI", ours: ["CollapsibleUI"], note: "Windows and Linux, since 1.6.0" },
            { theirs: "RemovedConnectionAlerts", ours: ["RelationshipNotifier"] },
          ] },
          { p: "No counterpart in PhoeCord: FriendNotifications, ChannelTabs, BetterFolders and PasscodeLock." },
        ],
      },
      {
        title: "Turn the plugins on",
        howto: true,
        blocks: [
          { ol: [
            "[Download PhoeCord](/download), install it and press **{gui-install-action}** on the **{gui-tab-install}** tab.",
            "Open the **{gui-tab-plugins}** tab, type a name into the search and turn the plugin on.",
            `Open Discord with the ${SHORTCUT} shortcut. The same list is there in Discord's settings: PhoeCord's section, page **{phoenix-sidebar-plugins}**.`,
          ] },
        ],
      },
      {
        title: "Import a BetterDiscord theme",
        howto: true,
        blocks: [
          { ol: [
            "In Phoenix open Discord's settings, then **{phoenix-sidebar-themes}** in PhoeCord's section.",
            "Press **{phoenix-themes-import}** and pick the `.theme.css` file. The button says Vencord, but both mods use the same kind of file.",
            "Click the imported theme to apply it.",
          ] },
          { p: "A theme made mostly of colours looks close to the original. A theme that moves things around will look like Discord in other colours." },
        ],
      },
    ],
    questions: [
      { q: "Can I use BetterDiscord and PhoeCord on one PC?", a: "Yes. BetterDiscord stays in your ordinary Discord, and PhoeCord works in Phoenix, which is a separate program." },
      { q: "My plugin is not in the table.", a: "Search the [plugins page](/plugins) by what the plugin does. If there is nothing, ask for it in [our Discord](" + DC + ")." },
    ],
  },
  {
    slug: "discord-phoenix-linux",
    title: "Discord Phoenix on Linux",
    description: "Install Discord Phoenix on Debian, Ubuntu, Mint, Fedora, openSUSE or Arch with PhoeCord: packages, needed libraries, commands, and what does not work.",
    lead: "Phoenix has a Linux version. This page installs it with PhoeCord, names the libraries it needs and says what does not work there yet.",
    sections: [
      {
        title: "What you need",
        blocks: [
          { ul: [
            "A 64-bit Intel or AMD PC (x86_64).",
            "`libxkbcommon-x11`, or Phoenix does not start. Debian, Ubuntu and Mint: `sudo apt install libxkbcommon-x11-0`. Arch: `sudo pacman -S libxkbcommon-x11`.",
            "`certutil`, so that PhoeCord's local certificate can be trusted. Debian, Ubuntu and Mint: `libnss3-tools`. Fedora: `nss-tools`. Arch: `nss`.",
          ] },
        ],
      },
      {
        title: "Install it",
        howto: true,
        blocks: [
          { ol: [
            "[Download PhoeCord](/download): the `.deb` for Debian, Ubuntu and Mint, the `.rpm` for Fedora and openSUSE.",
            "Install the file with `sudo apt install ./<file>` or `sudo dnf install ./<file>`.",
            "Open **PhoeCord** from the app menu.",
            "No Phoenix yet? On the **{gui-tab-install}** tab press **{gui-phoenix-install-action|Stable}**. PhoeCord downloads Discord's own Linux package.",
            "Press **{gui-install-action}**.",
            `Close any open Discord and start it with the ${SHORTCUT} entry in the app menu.`,
          ] },
          { p: "On Arch and other distributions take the `phoecord-*-linux-x86_64.tar.gz` archive from the [releases](https://github.com/Nanda070/phoecord/releases). It is the command line tool without a window:" },
          { code: "phoecord phoenix install             # if there is no Phoenix yet\nphoecord setup                       # certificate and proxy\nphoecord launch --channel phoenix" },
        ],
      },
      {
        title: "What works and what does not",
        blocks: [
          { p: `PhoeCord supports Phoenix Stable on Linux: ${list([STABLE, ...STABLE_OLDER], "en")}. Themes, the settings pages, menu entries and most plugins work.` },
          { p: "Not on Linux:" },
          { ul: [
            "[CharacterCounter](/plugins/CharacterCounter), volume above 200% ([VolumeBooster](/plugins/VolumeBooster)), [CustomSounds](/plugins/CustomSounds) and [WebScreenShare](/plugins/WebScreenShare).",
            "The owner crown in the member list and the automatic switch of streamer mode.",
            "Everything a plugin's own page calls Windows only.",
          ] },
          { p: "[NoMiddleClickPaste](/plugins/NoMiddleClickPaste) is there for Linux only: it stops the middle mouse button from pasting." },
        ],
      },
      {
        title: "If something is wrong",
        blocks: [
          { ul: [
            "Discord does not start: check `libxkbcommon-x11` first.",
            "Discord never connects: the certificate is not trusted. Install `certutil`, run `phoecord trust` and start Discord again.",
            "Nothing of PhoeCord shows: most likely Discord was started from its own menu entry. If it was not, read `loader.log` in `~/.local/share/phoecord/`.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Does it work with Discord from Flatpak?", a: "PhoeCord sees a Phoenix that sits in the Flatpak folder, but starting it from outside the sandbox has not been tested. Take the Phoenix that PhoeCord installs." },
      { q: "How is PhoeCord updated on Linux?", a: "The `.deb` and `.rpm` versions look for updates themselves. The PhoeCord window asks for your password to install one. The archive is never updated by itself." },
      { q: "How do I remove it?", a: "Press **{gui-uninstall}** in the PhoeCord window, then run `sudo apt remove phoecord` or `sudo dnf remove phoecord`." },
    ],
  },
  {
    slug: "discord-phoenix-mac",
    title: "Discord Phoenix on a Mac",
    description: "Discord Phoenix with plugins and themes on a Mac with Apple Silicon: what you need, how to get past the macOS warnings, and which plugins stay off.",
    lead: "PhoeCord works in Phoenix on Macs with Apple Silicon. macOS asks for a few permissions on the way. This page goes through them in order.",
    sections: [
      {
        title: "What you need",
        blocks: [
          { ul: [
            "A Mac with an M1 chip or newer. For Intel Macs there is no ready download, only [building from source](/wiki/development#build).",
            "macOS 13 Ventura or later.",
            "Discord Phoenix from Discord itself: **User Settings → Phoenix → Switch to Phoenix**. PhoeCord cannot install Phoenix on a Mac, so without that page in your settings you have to wait for early access.",
          ] },
        ],
      },
      {
        title: "Install PhoeCord",
        howto: true,
        blocks: [
          { ol: [
            "[Download](/download) the `.dmg` for Apple Silicon and drag **PhoeCord** into **Applications**.",
            "Open PhoeCord. macOS says it cannot verify the app. Press **Done**, not Move to Bin.",
            "Open **System Settings → Privacy & Security**, scroll down to the line about PhoeCord and press **Open Anyway**. You do this once.",
            "On the **{gui-tab-install}** tab press **{gui-install-action}**. macOS asks for your password to trust PhoeCord's local certificate.",
            "If Discord Phoenix is not in the list, macOS is hiding Discord's folder. Press **{gui-open-privacy}**, open **Full Disk Access**, turn PhoeCord on, then press **{gui-check-again}**.",
            "Quit Discord completely. Then open it from the PhoeCord window or with the `Discord … (PhoeCord)` app that PhoeCord puts into your own Applications folder. You can find it in Spotlight.",
          ] },
          { p: "Discord opened from the Dock or Finder starts without PhoeCord." },
        ],
      },
      {
        title: "What works",
        blocks: [
          { p: `PhoeCord supports Phoenix Stable ${list(MACOS, "en")} on a Mac. These parts work: plugins that change Discord's traffic, PhoeCord's settings pages, themes, entries in the right-click menus, and part of the on-screen plugins.` },
          { p: "The rest of the on-screen plugins stay off, because they are not ported to Apple Silicon yet. PhoeCord's own Plugins page marks them. PhoeCord starts its own re-signed copy of Phoenix and does not change Discord's app, so you may have to sign in once more." },
        ],
      },
      {
        title: "If something is wrong",
        blocks: [
          { ul: [
            "\"PhoeCord is damaged\": run `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` in Terminal and open the app again.",
            "Discord is not started because macOS does not trust the certificate: run `phoecord trust` in Terminal and enter your Mac password.",
            "Phoenix is gone from the list after an update to 1.5.10 or newer: remove PhoeCord from Full Disk Access and add it again.",
            "\"Build expired\": turn on **{phoenix-pc-no-expiry}** on PhoeCord's page in Discord's settings.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Can PhoeCord open Phoenix without early access on a Mac?", a: "No. It cannot download Phoenix there, and on current Mac builds it cannot get past Discord's own access screen either." },
      { q: "How do I remove PhoeCord?", a: "Press **{gui-uninstall}** in the PhoeCord window first, then move the app to the Bin." },
    ],
  },
  {
    slug: "discord-blocked",
    title: "Discord does not open in your country",
    description: "Discord is blocked on your network? How to use the experimental Bypass tab in PhoeCord, what each status means, and what to do when nothing works.",
    lead: "PhoeCord has an experimental Bypass tab that looks for a way through to Discord by itself. It may not work on your network. Here is how to try it.",
    sections: [
      {
        title: "What the Bypass tab does",
        blocks: [
          { p: "PhoeCord checks sign-in, chat, and pictures and files, each on its own. If they answer, it changes nothing. If not, it tries one method after another and remembers what worked on this network." },
          { p: "Only Discord's traffic is meant to be changed. Other sites and games stay as they are, and your traffic does not go through anybody else's servers. If the network gives false addresses for Discord, PhoeCord asks a public DNS service (Cloudflare, Google or AdGuard) for the right ones." },
          { note: "This is an experimental feature. It may not work on your network, and it can stop working when the network changes. It is off until you switch it on." },
        ],
      },
      {
        title: "Switch it on",
        howto: true,
        blocks: [
          { ol: [
            "[Download PhoeCord](/download), install it and press **{gui-install-action}** on the **{gui-tab-install}** tab.",
            "Go to the **{gui-tab-bypass}** tab and turn on **{gui-bypass-switch}**. Leave **{gui-bypass-far}** on **{gui-bypass-far-light}** for now.",
            "Close Discord completely, also in the tray, and open it from the PhoeCord window.",
            "Watch the **{gui-tab-bypass}** tab. The first search can take a few minutes. **{gui-bypass-working}** means sign-in and chat work.",
            "Join a voice channel once. If nobody hears you, stay for a minute, leave and join again: PhoeCord then tries another method for voice.",
          ] },
          { p: "Without a driver, voice can be helped only in Discord Phoenix on Windows." },
        ],
      },
      {
        title: "Windows: when that is not enough",
        blocks: [
          { p: "On the same tab press **{gui-bypass-flow-download}**, then **{gui-bypass-ask-go}**. Windows asks for administrator rights once. Flow adds a service, which PhoeCord starts only when it is needed, and WinDivert, a driver that can change network packets." },
          { ul: [
            "An antivirus may object to WinDivert. If it blocks a file, PhoeCord goes on without Flow.",
            "A game's anti-cheat may not accept the driver. The switch **{gui-bypass-games-switch}** stops Flow for that time. It is off until you turn it on.",
            "**{gui-bypass-flow-remove}** on the Flow card takes the service, the driver and the folder off your PC again.",
          ] },
        ],
      },
      {
        title: "What the status says",
        blocks: [
          { table: { head: ["Status", "What to do"], rows: [
            ["{gui-bypass-not-running}", "Open Discord from the PhoeCord window"],
            ["{gui-bypass-checking}", "Wait. PhoeCord is trying the methods"],
            ["{gui-bypass-working}", "Nothing. The lines below show each part"],
            ["{gui-bypass-failed}", "Press **{gui-bypass-pick-button}**, download Flow on Windows, or try another network"],
            ["{gui-bypass-offline}", "This does not look like a block. Check your internet"],
            ["{gui-bypass-other-tool}", "zapret, GoodbyeDPI or something similar is on. Keep one of the two"],
            ["{gui-bypass-upstream}", "Discord goes through the proxy from **{gui-tab-settings}**. Clear it there if you want PhoeCord to search"],
          ] } },
        ],
      },
      {
        title: "When nothing works",
        blocks: [
          { ul: [
            "Close other bypass tools and VPNs and press **{gui-bypass-pick-button}**. Or keep the one that works for you and switch PhoeCord's bypass off.",
            "Try another network, for example your phone's hotspot.",
            "If you have a proxy of your own, enter it on the **{gui-tab-settings}** tab under **{gui-settings-upstream}**.",
            "Discord hangs before its window opens? That is its updater. The methods without a driver do not cover it.",
            "Tell us in [Discord](" + DC + ") or on [GitHub](https://github.com/Nanda070/phoecord/issues), and attach `bypass-status.json` from PhoeCord's data folder (Windows: `%APPDATA%\\phoecord`). It holds no addresses and no network names.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Is this a VPN?", a: "No. There is no server in between and your address stays the same. It changes only how your PC talks to Discord." },
      { q: "Does it open other blocked sites?", a: "No, it is only for Discord." },
      { q: "I already use a VPN or zapret. Do I need this?", a: "If Discord works for you, no. PhoeCord can also send its connections through your own proxy: **{gui-tab-settings}**, **{gui-settings-upstream}**." },
    ],
  },
];
