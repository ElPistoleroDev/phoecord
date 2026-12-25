// The guides: one page per topic, in English, Russian and Turkish, for people who come from a search
// with a problem. Facts come from the FAQ, the wiki, docs/PLUGINS.md and docs/RUNBOOK.md; the names
// of buttons come from the app itself ({key}, see ../ui.ts). After changing a guide, check it
// against the released version and update CHECKED.
import type { SiteLang } from "../../i18n";
import type { Guide } from "./types.ts";
import { en } from "./en.ts";
import { ru } from "./ru.ts";
import { tr } from "./tr.ts";

export type { Guide, GuideBlock, GuideSection } from "./types.ts";

/** The release and the day the guides were last checked against. */
export const CHECKED = { version: "1.5.11", date: "2026-12-25" };

export const GUIDE_LANGS: SiteLang[] = ["en", "ru", "tr"];
export const GUIDES: Record<SiteLang, Guide[]> = { en, ru, tr };

/** The address of the guides' list or of one guide. */
export function guidePath(lang: SiteLang, slug = ""): string {
  return `${lang === "en" ? "" : `/${lang}`}/guides${slug && `/${slug}`}`;
}

/** The words around the guides. `note` is the FAQ's own sentence (a test holds the two together). */
export const GUIDE_WORDS = {
  en: {
    title: "Guides",
    pageTitle: "Discord Phoenix guides: plugins, install, Linux, Mac",
    description: "Step by step help for Discord Phoenix: getting it, plugins and themes from Vencord and BetterDiscord, Linux, Mac, and blocked networks.",
    lead: "Step by step help for Discord Phoenix, Discord's new native client, and for PhoeCord on it.",
    back: "All guides",
    more: "More guides",
    questions: "Questions",
    checked: "Checked against PhoeCord {v}, 25 December 2026.",
    note: "Modifying the Discord client is against Discord's Terms of Service, as with Vencord and every other client mod.",
    siteLanguage: "",
    download: "Download PhoeCord",
    help: "Ask in our Discord",
    table: { plugin: "Plugin", what: "What it does", state: "State", theirs: "BetterDiscord plugin", ours: "In PhoeCord", note: "Good to know" },
  },
  ru: {
    title: "Инструкции",
    pageTitle: "Инструкции по Discord Phoenix: плагины, установка, Linux, Mac",
    description: "Пошаговая помощь по Discord Phoenix: как его получить, как перенести плагины и темы из Vencord и BetterDiscord, Linux, Mac и сети с блокировкой.",
    lead: "Пошаговая помощь по Discord Phoenix, новому нативному клиенту Discord, и по PhoeCord в нём.",
    back: "Все инструкции",
    more: "Другие инструкции",
    questions: "Вопросы",
    checked: "Сверено с PhoeCord {v} 25 декабря 2026 года.",
    note: "Модификация клиента Discord нарушает Условия использования Discord, как Vencord и любой другой мод.",
    siteLanguage: "",
    download: "Скачать PhoeCord",
    help: "Спросить в нашем Discord",
    table: { plugin: "Плагин", what: "Что делает", state: "Статус", theirs: "Плагин BetterDiscord", ours: "В PhoeCord", note: "Что учесть" },
  },
  tr: {
    title: "Rehberler",
    pageTitle: "Discord Phoenix rehberleri: eklentiler, kurulum, Linux, Mac",
    description: "Discord Phoenix için adım adım yardım: nasıl kurulur, Vencord ve BetterDiscord eklentileri ve temaları nasıl taşınır, Linux, Mac ve engelli ağlar.",
    lead: "Discord'un yeni yerel istemcisi Discord Phoenix ve onun üzerinde çalışan PhoeCord için adım adım yardım.",
    back: "Tüm rehberler",
    more: "Diğer rehberler",
    questions: "Sorular",
    checked: "PhoeCord {v} ile karşılaştırılarak kontrol edildi, 25 Aralık 2026.",
    note: "Discord istemcisini değiştirmek, Vencord ve diğer tüm istemci modlarında olduğu gibi, Discord'un Hizmet Koşulları'na aykırıdır.",
    siteLanguage: "Yalnızca rehberler Türkçe; bağlantı verilen diğer sayfalar İngilizce.",
    download: "PhoeCord'u indir",
    help: "Discord sunucumuzda sor",
    table: { plugin: "Eklenti", what: "Ne yapar", state: "Durum", theirs: "BetterDiscord eklentisi", ours: "PhoeCord'da", note: "Bilmen gereken" },
  },
} satisfies Record<SiteLang, unknown>;

/** A plugin's state in the page's language; the site's own words for English and Russian. */
export const STATE_TR = { done: "Hazır", partial: "Kısmen", planned: "Planlandı", replaced: "Yerleşik", na: "Uygulanamaz" } as const;
