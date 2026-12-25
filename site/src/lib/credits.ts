// The credits page: the team and thanks, in English, Russian and Turkish.

import type { Lang } from "../i18n";

type Text = Record<Lang, string>;

export interface Link {
  label: string;
  href: string;
}

export interface Member {
  name: string;
  role: Text;
  /** What this person works on in PhoeCord. */
  area: Text;
  handle?: string;
  links: Link[];
}

const gh = (path: string) => `https://github.com/${path}`;

export const GROUP_LINKS: Link[] = [
  { label: "GitHub", href: "https://github.com/nanda070" },
  { label: "ChetTeam", href: "https://github.com/orgs/ChetTeam" },
];

/** The contact block's label for the person who answers mail: a founder, not the only developer. */
export const FOUNDER_ROLE: Text = { en: "Founder / maintainer", ru: "Основатель, мейнтейнер", tr: "Kurucu, geliştirici" };

export const TEAM: Member[] = [
  {
    name: "Nanda",
    role: { en: "Founder, main developer", ru: "Основатель, главный разработчик", tr: "Kurucu, ana geliştirici" },
    area: {
      en: "Reverse engineering of Phoenix, the loader, the Plugin API, most of the plugins and themes, Bypass and Flow, security and releases.",
      ru: "Реверс Phoenix, загрузчик, Plugin API, большая часть плагинов и тем, Bypass и Flow, безопасность и релизы.",
      tr: "Phoenix'in tersine mühendisliği, yükleyici, Plugin API, eklentilerin ve temaların çoğu, Engel aşma ve Flow, güvenlik ve sürümler.",
    },
    handle: "nandak070",
    links: [
      { label: "GitHub", href: gh("Nanda070") },
      { label: "Telegram", href: "https://t.me/nanda070" },
    ],
  },
  {
    name: "ken",
    role: { en: "Main developer", ru: "Main developer", tr: "Ana geliştirici" },
    area: {
      en: "The proxy, the transport, the in-process hooks, Phoenix's menus and settings pages, QuestMaster's windows, PermissionsViewer and ViewIcons.",
      ru: "Прокси, транспорт, хуки внутри Phoenix, меню и страницы настроек, окна QuestMaster, PermissionsViewer и ViewIcons.",
      tr: "Proxy, taşıma, süreç içi hook'lar, Phoenix'in menüleri ve ayar sayfaları, QuestMaster'ın pencereleri, PermissionsViewer ve ViewIcons.",
    },
    handle: "Kennurken",
    links: [{ label: "GitHub", href: gh("Kennurken") }],
  },
  {
    name: "matvee",
    role: { en: "Main developer", ru: "Main developer", tr: "Ana geliştirici" },
    area: {
      en: "Reverse engineering, the theme engine, role colours (RoleColorEverywhere, BetterRoleDot), ColorSighted and PlainFolderIcon.",
      ru: "Реверс, движок тем, цвета ролей (RoleColorEverywhere, BetterRoleDot), ColorSighted и PlainFolderIcon.",
      tr: "Tersine mühendislik, tema motoru, rol renkleri (RoleColorEverywhere, BetterRoleDot), ColorSighted ve PlainFolderIcon.",
    },
    handle: "matveee",
    links: [{ label: "GitHub", href: gh("matveee") }],
  },
  {
    name: "buslan",
    role: { en: "Main developer, media manager", ru: "Main developer, медиа-менеджер", tr: "Ana geliştirici, medya sorumlusu" },
    area: {
      en: "Voice and typing plugins (CallTimer, UserVoiceShow, VolumeBooster, TypingIndicator), the GIF provider switch, and PhoeCord's media.",
      ru: "Плагины голоса и набора текста (CallTimer, UserVoiceShow, VolumeBooster, TypingIndicator), выбор источника GIF и медиа PhoeCord.",
      tr: "Ses ve yazma eklentileri (CallTimer, UserVoiceShow, VolumeBooster, TypingIndicator), GIF kaynağı seçimi ve PhoeCord'un medyası.",
    },
    handle: "Buslan07",
    links: [{ label: "GitHub", href: gh("Buslan07") }],
  },
  {
    name: "meeeooooowwwwwww",
    role: { en: "Main developer", ru: "Main developer", tr: "Ana geliştirici" },
    area: {
      en: "Plugins: status rings, folders, menus, reviews, TimezoneDB, SuperReactionTweaks, MutedServersActivityBadge and AccountPanelServerProfile.",
      ru: "Плагины: кольца статуса, папки, меню, отзывы, TimezoneDB, SuperReactionTweaks, MutedServersActivityBadge и AccountPanelServerProfile.",
      tr: "Eklentiler: durum halkaları, klasörler, menüler, değerlendirmeler, TimezoneDB, SuperReactionTweaks, MutedServersActivityBadge ve AccountPanelServerProfile.",
    },
    handle: "meeeooooowwwwwww",
    links: [{ label: "GitHub", href: gh("meeeooooowwwwwww") }],
  },
  {
    name: "jinjer",
    role: { en: "Main developer", ru: "Main developer", tr: "Ana geliştirici" },
    area: {
      en: "Pictures and video inside Phoenix (ImageZoom, PictureInPicture, VoiceDownload), StickerPaste, BetterUploadButton, LoadingQuotes and role colours in voice channels.",
      ru: "Картинки и видео внутри Phoenix (ImageZoom, PictureInPicture, VoiceDownload), StickerPaste, BetterUploadButton, LoadingQuotes и цвета ролей в голосовых каналах.",
      tr: "Phoenix'in içinde resim ve video (ImageZoom, PictureInPicture, VoiceDownload), StickerPaste, BetterUploadButton, LoadingQuotes ve ses kanallarında rol renkleri.",
    },
    handle: "Jinjer07",
    links: [{ label: "GitHub", href: gh("Jinjer07") }],
  },
  {
    name: "ctyzc",
    role: { en: "Main developer", ru: "Main developer", tr: "Ana geliştirici" },
    area: {
      en: "PhoeCord on macOS, the website, and plugin windows and menus inside Phoenix.",
      ru: "PhoeCord на macOS, сайт, окна и меню плагинов внутри Phoenix.",
      tr: "macOS'ta PhoeCord, web sitesi, Phoenix'in içindeki eklenti pencereleri ve menüleri.",
    },
    handle: "ctyzc",
    links: [{ label: "GitHub", href: gh("ctyzc") }],
  },
  {
    name: "ibryew",
    role: { en: "Main developer", ru: "Main developer", tr: "Ana geliştirici" },
    area: {
      en: "Chat input plugins: NoMaskedUrlPaste, NoServerEmojis, NoMiddleClickPaste.",
      ru: "Плагины поля ввода: NoMaskedUrlPaste, NoServerEmojis, NoMiddleClickPaste.",
      tr: "Mesaj kutusu eklentileri: NoMaskedUrlPaste, NoServerEmojis, NoMiddleClickPaste.",
    },
    handle: "ibryew",
    links: [{ label: "GitHub", href: gh("ibryew") }],
  },
  {
    name: "Mark",
    role: { en: "Creative vision", ru: "Идейный вдохновитель", tr: "Fikir babası" },
    area: {
      en: "Ideas and direction across Cheterin Group.",
      ru: "Идеи и направление для всей Cheterin Group.",
      tr: "Cheterin Group'un tamamı için fikirler ve yön.",
    },
    handle: "schizophrenogenic",
    links: [],
  },
];

/** The line under the team: everyone else who contributed, with the GitHub contributors list. */
export const OTHERS: Text = {
  en: "And everyone else who has contributed to the project",
  ru: "И все остальные, кто внёс вклад в проект",
  tr: "Ve projeye katkıda bulunan herkes",
};
export const CONTRIBUTORS = "https://github.com/Nanda070/phoecord/graphs/contributors";

export const HELPED: Record<Lang, string[]> = {
  en: [
    "coffee (industrial amounts)",
    "no sleep",
    "Ghidra, all 11,300 correlations of it",
    "that one green test",
    "one `git add -A` we don't talk about",
  ],
  ru: [
    "кофе (промышленными объёмами)",
    "недосып",
    "Ghidra и все её 11 300 сопоставлений",
    "тот самый зелёный тест",
    "один `git add -A`, о котором мы не говорим",
  ],
  tr: [
    "kahve (endüstriyel miktarda)",
    "uykusuzluk",
    "Ghidra, 11.300 eşleştirmesinin hepsi",
    "o tek yeşil test",
    "hakkında konuşmadığımız bir `git add -A`",
  ],
};

export const THANKS: { name: string; href: string; text: Text }[] = [
  {
    name: "Vencord",
    href: "https://vencord.dev",
    text: {
      en: "Plugin names, settings and parts of the plugin code come from Vencord and its plugin authors, with attribution (GPL-3.0).",
      ru: "Названия плагинов, настройки и часть кода плагинов взяты у Vencord и авторов его плагинов, с указанием авторства (GPL-3.0).",
      tr: "Eklenti adları, ayarlar ve eklenti kodunun bir kısmı Vencord'dan ve onun eklentilerini yazanlardan geliyor, kaynağı belirtilerek (GPL-3.0).",
    },
  },
  {
    name: "Zed · GPUI",
    href: "https://github.com/zed-industries/zed",
    text: {
      en: "The open-source UI framework Phoenix is built on; a reference build of it is how we read Phoenix.",
      ru: "Открытый UI-фреймворк, на котором построен Phoenix; по его эталонной сборке мы читаем Phoenix.",
      tr: "Phoenix'in üzerine kurulduğu açık kaynaklı arayüz çatısı; Phoenix'i onun referans derlemesine bakarak okuyoruz.",
    },
  },
  {
    name: "PDSTheme",
    href: "https://github.com/PrikolProvider/PDSTheme",
    text: {
      en: "PrikolProvider's theme editor: its CSS generator, presets and palette randomizer are ported into PhoeCord's setup (MIT).",
      ru: "Редактор тем от PrikolProvider: его генератор CSS, пресеты и случайные палитры перенесены в установщик PhoeCord (MIT).",
      tr: "PrikolProvider'ın tema düzenleyicisi: CSS üreteci, hazır ayarları ve rastgele paletleri PhoeCord'un kurulum uygulamasına taşındı (MIT).",
    },
  },
  {
    name: "Wasmtime",
    href: "https://wasmtime.dev",
    text: {
      en: "The Bytecode Alliance runtime that keeps third-party plugins in their sandbox.",
      ru: "Рантайм Bytecode Alliance, который держит сторонние плагины в песочнице.",
      tr: "Bytecode Alliance'ın çalışma ortamı; üçüncü taraf eklentileri korumalı alanda tutar.",
    },
  },
  {
    name: "minisign",
    href: "https://jedisct1.github.io/minisign/",
    text: {
      en: "Signs every release, so an installed PhoeCord only takes updates from us.",
      ru: "Подписывает каждый релиз, поэтому установленный PhoeCord принимает обновления только от нас.",
      tr: "Her sürümü imzalar, böylece kurulu PhoeCord yalnızca bizden güncelleme alır.",
    },
  },
];
