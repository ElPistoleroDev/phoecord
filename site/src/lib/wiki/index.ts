// The wiki: one page per topic (`/wiki/<slug>/`), every page in English, Russian and Turkish.
// Facts come from the code and the repository's docs (ARCHITECTURE, RUNBOOK, SECURITY, BYPASS,
// plugins/*); lists that the code knows (plugins, settings, commands) are read from it at build
// time. Steps to follow belong in a guide, the wiki links there.
//
// In a text: `code`, **bold**, [text](url); a link to `/wiki/config#files` gets the language's prefix;
// `{gui-tab-plugins}` is the app's own word (../ui.ts); `{#built}` and `{#network}` are the number of
// plugins.
import { LANGS, t, type Lang } from "../../i18n.ts";
import { loadPlugins } from "../plugins.ts";
import type { Block } from "../richtext.ts";
import { withAppText } from "../ui.ts";
import { PAGE as start } from "./start.ts";
import { PAGE as launch } from "./launch.ts";
import { PAGE as window } from "./window.ts";
import { PAGE as settings } from "./settings.ts";
import { PAGE as plugins } from "./plugins.ts";
import { PAGE as themes } from "./themes.ts";
import { PAGE as updates } from "./updates.ts";
import { PAGE as bypass } from "./bypass.ts";
import { PAGE as commands } from "./commands.ts";
import { PAGE as config } from "./config.ts";
import { PAGE as files } from "./files.ts";
import { PAGE as troubleshooting } from "./troubleshooting.ts";
import { PAGE as howItWorks } from "./how-it-works.ts";
import { PAGE as privacy } from "./privacy.ts";
import { PAGE as pluginDev } from "./plugin-dev.ts";
import { PAGE as development } from "./development.ts";
import { PAGE as glossary } from "./glossary.ts";
import type { GroupId, Page, T, TBlock, TPage } from "./types.ts";

export type { Page, Section } from "./types.ts";

export const PAGES: TPage[] = [
  start, launch, window, settings, plugins, themes, updates, bypass,
  commands, config, files, troubleshooting, howItWorks, privacy, pluginDev, development, glossary,
];

export const GROUPS: { id: GroupId; title: [string, string, string] }[] = [
  { id: "start", title: ["Start here", "С чего начать", "Buradan başla"] },
  { id: "use", title: ["Using PhoeCord", "Как пользоваться", "PhoeCord'u kullanmak"] },
  { id: "reference", title: ["Reference", "Справочник", "Başvuru"] },
  { id: "inside", title: ["Under the hood", "Как это устроено", "Perde arkası"] },
  { id: "developers", title: ["For developers", "Для разработчиков", "Geliştiriciler için"] },
];

/** Where each section of the one-page wiki (up to December 2026) is now: `/wiki/#install` still lands. */
export const MOVED: Record<string, string> = {
  overview: "/wiki/start#overview",
  "quick-start": "/wiki/start#quick-start",
  requirements: "/wiki/start#requirements",
  install: "/guides/install-phoecord",
  launch: "/wiki/launch#launch",
  bypass: "/wiki/bypass#bypass",
  "plugins-use": "/wiki/plugins#plugins-use",
  "settings-pages": "/wiki/settings#settings-pages",
  "plugin-notes": "/wiki/plugins",
  "vencord-migration": "/wiki/updates#vencord-migration",
  commands: "/wiki/commands#commands",
  config: "/wiki/config#config",
  themes: "/wiki/themes#themes",
  "how-it-works": "/wiki/how-it-works#how-it-works",
  security: "/wiki/privacy#security",
  data: "/wiki/files#data",
  troubleshooting: "/wiki/troubleshooting#troubleshooting",
  "plugin-dev": "/wiki/plugin-dev#plugin-dev",
  events: "/wiki/plugin-dev#events",
  rights: "/wiki/plugin-dev#rights",
  publishing: "/wiki/plugin-dev#publishing",
  porting: "/wiki/plugin-dev#porting",
  build: "/wiki/development#build",
  contributing: "/wiki/development#contributing",
  releases: "/wiki/development#releases",
  glossary: "/wiki/glossary#glossary",
};

/** The address of the wiki's index or of one page of it. */
export function wikiPath(lang: Lang, slug = ""): string {
  return `${t(lang).prefix}/wiki${slug && `/${slug}`}`;
}

/** Links inside our own texts (`](/wiki/config)`) in the language's part of the site. */
export function ownLinks(lang: Lang, text: string): string {
  return text.replace(/\]\(\/(?!(?:ru|tr)\/)/g, `](${t(lang).prefix}/`);
}

const counts = (() => {
  const built = loadPlugins().filter((p) => p.status === "done" || p.status === "partial");
  return { built: built.length, network: built.filter((p) => p.layer === "network").length, mixed: built.filter((p) => p.layer === "network+ui").length };
})();

export function text(value: T, lang: Lang): string {
  const own = typeof value === "string" ? value : value[LANGS.indexOf(lang)];
  return withAppText(lang, ownLinks(lang, own.replace(/\{#(built|network|mixed)\}/g, (_m, k: keyof typeof counts) => String(counts[k]))));
}

function block(b: TBlock, lang: Lang): Block {
  if (typeof b === "function") return b(lang);
  const all = (list: T[]) => list.map((x) => text(x, lang));
  // Code is shown as it is written: its braces are its own.
  if ("code" in b) return { code: typeof b.code === "string" ? b.code : b.code[LANGS.indexOf(lang)] };
  if ("p" in b) return { p: text(b.p, lang) };
  if ("note" in b) return { note: text(b.note, lang) };
  if ("ul" in b) return { ul: all(b.ul) };
  if ("ol" in b) return { ol: all(b.ol) };
  return { table: { head: all(b.table.head), rows: b.table.rows.map(all) } };
}

function render(p: TPage, lang: Lang): Page {
  return {
    slug: p.slug, group: p.group, title: text(p.title, lang), short: text(p.short ?? p.title, lang), lead: text(p.lead, lang), description: text(p.description, lang),
    sections: p.sections.map((s) => ({ id: s.id, title: text(s.title, lang), blocks: s.blocks.map((b) => block(b, lang)) })),
  };
}

const cache = new Map<Lang, Page[]>();

/** The wiki's pages in `lang`, in the order of its contents. */
export function wikiPages(lang: Lang): Page[] {
  if (!cache.has(lang)) cache.set(lang, PAGES.map((p) => render(p, lang)));
  return cache.get(lang)!;
}
