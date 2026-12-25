// How each plugin is used and what it does not do, in three languages: the part of a plugin's page
// and of the wiki's plugin list that no code says. What a plugin does, its settings and defaults,
// whether it needs a restart and the release it came with are read from the code at build time.
// plugins.test.ts holds this to docs/PLUGINS.md: every plugin that is built has an entry.
import type { Lang } from "../../i18n";
import type { Plugin } from "../plugins.ts";
import { appText, pluginWord } from "../ui.ts";
import { EMOJI } from "./emoji.ts";
import { LOOK } from "./look.ts";
import { MEDIA } from "./media.ts";
import { MESSAGES } from "./messages.ts";
import { NOTIFICATIONS } from "./notifications.ts";
import { PEOPLE } from "./people.ts";
import { SERVERS } from "./servers.ts";
import { TOOLS } from "./tools.ts";
import type { GroupId, Help } from "./types.ts";
import { VOICE } from "./voice.ts";
import { WRITING } from "./writing.ts";

export type { GroupId, Help } from "./types.ts";

export const HELP: Record<string, Help> = {
  ...MESSAGES, ...WRITING, ...MEDIA, ...EMOJI, ...VOICE, ...PEOPLE, ...SERVERS, ...NOTIFICATIONS, ...LOOK, ...TOOLS,
};

/** The groups, in the wiki's order. */
export const GROUPS: { id: GroupId; en: string; ru: string; tr: string }[] = [
  { id: "messages", en: "Reading messages", ru: "Чтение сообщений", tr: "Mesajları okumak" },
  { id: "writing", en: "Writing and sending", ru: "Набор и отправка", tr: "Yazmak ve göndermek" },
  { id: "media", en: "Pictures, videos and files", ru: "Картинки, видео и файлы", tr: "Resimler, videolar ve dosyalar" },
  { id: "emoji", en: "Emoji, stickers and GIFs", ru: "Эмодзи, стикеры и GIF", tr: "Emoji, çıkartma ve GIF" },
  { id: "voice", en: "Voice, calls and streams", ru: "Голос, звонки и трансляции", tr: "Ses, aramalar ve yayınlar" },
  { id: "people", en: "People, profiles and roles", ru: "Люди, профили и роли", tr: "Kişiler, profiller ve roller" },
  { id: "servers", en: "Servers, channels and DMs", ru: "Серверы, каналы и ЛС", tr: "Sunucular, kanallar ve DM'ler" },
  { id: "notifications", en: "Notifications and sounds", ru: "Уведомления и звуки", tr: "Bildirimler ve sesler" },
  { id: "look", en: "Look and window", ru: "Внешний вид и окно", tr: "Görünüm ve pencere" },
  { id: "activity", en: "Status and music", ru: "Статус и музыка", tr: "Durum ve müzik" },
  { id: "privacy", en: "Privacy", ru: "Приватность", tr: "Gizlilik" },
  { id: "tools", en: "Tools", ru: "Инструменты", tr: "Araçlar" },
];

/** Where a plugin works: `yes`, `part`, `no`, or `some` (where PhoeCord finds what it needs). */
export type Works = "yes" | "part" | "no" | "some";
const WORKS: Record<string, Works> = { Y: "yes", P: "part", N: "no", S: "some" };

/** Windows, Linux and macOS on Discord Phoenix, and the ordinary (Electron) Discord. */
export function systemsOf(p: Plugin): { windows: Works; linux: Works; macos: Works; electron: Works } {
  const on = HELP[p.name]?.on ?? (p.layer === "network" ? "YYY" : "YYS");
  return {
    windows: WORKS[on[0]], linux: WORKS[on[1]], macos: WORKS[on[2]],
    electron: p.layer === "network" ? "yes" : p.layer === "network+ui" ? "part" : "no",
  };
}

/** Settings a later release added to a plugin that was there before: `VoiceMessages.showButton`. */
export const SETTING_SINCE: Record<string, string> = {
  "VoiceMessages.showButton": "1.6.0",
  "VoiceMessages.microphone": "1.6.0",
  "SuperReactionTweaks.alwaysSuper": "1.6.0",
  "VolumeBooster.exactVolume": "1.6.0",
  "FixEmbeds.fixReceived": "1.6.0",
};

/** How to use a plugin, in `lang`, with the app's words put in; null when there is no entry. */
export function helpText(name: string, lang: Lang): string | null {
  const help = HELP[name];
  if (!help) return null;
  return help[lang].replace(/\{(:?)([a-z_][\w-]*)\}/g, (_m, own: string, key: string) => (own ? pluginWord(name, key, lang) : appText(lang, key)));
}
