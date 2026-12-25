// Reads the plugin tables of docs/PLUGINS.md at build time, so the site's plugin list
// never drifts from the repository's single source of truth.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import type { Lang } from "../i18n";

export type Section = "vencord" | "core" | "userplugin" | "desktop";
export type Layer = "network" | "network+ui" | "ui" | "theme" | "replaced" | "na";
export type Status = "done" | "partial" | "planned" | "replaced" | "na";
export interface Plugin {
  name: string;
  description: string;
  layer: Layer;
  /** The release it came with ("1.4.3"), or "—" (not built, replaced or not applicable). */
  since: string;
  status: Status;
  /** The "Where" cell as written (Markdown): what is done, by which task, what is left. */
  note: string;
  section: Section;
  /** The page's URL segment: the name with every run of other characters turned into "-". */
  slug: string;
}

/** `since` as the release filter's value: its minor release ("1.4.3" → "1.4"), or "none". */
export function releaseOf(since: string): string {
  return /^(\d+\.\d+)\.\d+$/.exec(since)?.[1] ?? "none";
}

/** The release filter's values, newest first. */
export function releasesOf(plugins: Plugin[]): string[] {
  const found = new Set(plugins.map((p) => releaseOf(p.since)).filter((r) => r !== "none"));
  return [...found].sort((a, b) => b.localeCompare(a, "en", { numeric: true }));
}

/** A plugin name as a URL segment: `ClearURLs` stays, `WebRichPresence (arRPC)` → `WebRichPresence-arRPC`. */
export function slugOf(name: string): string {
  return name.replace(/[^A-Za-z0-9]+/g, "-").replace(/^-|-$/g, "");
}

const SECTIONS: Record<string, Section> = {
  "vencord plugins": "vencord",
  "vencord core modules": "core",
  "owner's userplugins": "userplugin",
  "other desktop plugins": "desktop",
};

/** The section a `##` heading opens; a suffix like "(2.4.23)" is ignored. */
function sectionOf(heading: string): Section | null {
  return SECTIONS[heading.replace(/\s*\([^)]*\)\s*$/, "").trim().toLowerCase()] ?? null;
}

/** Splits a Markdown table row on unescaped pipes; `\|` stays inside its cell. */
function cells(row: string): string[] {
  const inner = row.trim().replace(/^\|/, "").replace(/\|$/, "");
  return inner.split(/(?<!\\)\|/).map((c) => c.replace(/\\\|/g, "|").trim());
}

function layerOf(text: string): Layer {
  if (text.includes("⛔")) return "na";
  if (text.includes("♻️")) return "replaced";
  if (text.includes("🖌️")) return "theme";
  if (text.includes("🌐") && text.includes("🎨")) return "network+ui";
  if (text.includes("🌐")) return "network";
  return "ui";
}

function statusOf(layer: Layer, where: string): Status {
  if (layer === "na") return "na";
  if (layer === "replaced") return "replaced";
  // "✅ 2.4.14 (…)" marks a row done as well as "done: …".
  const w = where.replace(/^✅\s*/, "done ").toLowerCase();
  if (w.startsWith("done")) return "done";
  if (w.startsWith("partial")) return "partial";
  return w === "not scheduled" ? "na" : "planned";
}

/** Strips Markdown code ticks and links from a description cell. */
function plain(text: string): string {
  return text.replace(/`([^`]*)`/g, "$1").replace(/\[([^\]]*)\]\([^)]*\)/g, "$1");
}

export function parsePluginsMd(md: string): Plugin[] {
  const out: Plugin[] = [];
  let section: Section | null = null;
  for (const line of md.split(/\r?\n/)) {
    const heading = /^##\s+(.+)$/.exec(line);
    if (heading) {
      section = sectionOf(heading[1]);
      continue;
    }
    if (!section || !line.startsWith("|")) continue;
    const c = cells(line);
    if (c.length < 5 || /^:?-+/.test(c[0]) || c[0] === "Plugin" || c[0] === "Module") continue;
    const layer = layerOf(c[2]);
    out.push({
      name: c[0],
      description: plain(c[1]),
      layer,
      since: c[3],
      status: statusOf(layer, c[4]),
      note: c[4],
      section,
      slug: slugOf(c[0]),
    });
  }
  return out;
}

/** A search result's text: `head`, then as many of `more` as fit in 160 characters. */
function fit(head: string, more: string[]): string {
  let out = head;
  if (out.length > 160) out = `${out.slice(0, 158).replace(/[\s,;:(]+\S*$/, "")}…`;
  for (const m of more) if (out.length + 1 + m.length <= 160) out += ` ${m}`;
  return out;
}

/**
 * The plugin page's title and description for search results. `what` is what the plugin does, in the
 * page's language, or null when nobody wrote it down in that language. A plugin PhoeCord does not
 * have says so.
 */
export function searchText(p: Plugin, what: string | null, lang: Lang): { title: string; description: string } {
  const does = what && what.replace(/[.\s]+$/, "");
  const head = (start: string) => (does ? `${start}: ${does}.` : `${start}.`);
  const built = p.status === "done" || p.status === "partial";
  const only = p.name === "NoTrack";
  if (lang === "ru") {
    const title = built ? `${p.name}: плагин для Discord Phoenix` : `${p.name} и Discord Phoenix`;
    if (p.status === "replaced") return { title, description: fit(head(`${p.name} в Discord Phoenix`), ["Отдельный плагин не нужен, это уже есть в PhoeCord или Discord."]) };
    if (!built) return { title, description: fit(`${p.name} для Discord Phoenix: в PhoeCord этого плагина нет.`, does ? [`Что он делает: ${does}.`] : []) };
    return {
      title,
      description: fit(head(`${p.name} для Discord Phoenix`), [
        p.status === "partial" ? "Работает не целиком." : `В PhoeCord с версии ${p.since}, бесплатно.`,
        only ? "Включён сразу." : "По умолчанию выключен.",
        ...(p.layer === "network" ? ["Работает и в обычном Discord."] : []),
      ]),
    };
  }
  if (lang === "tr") {
    const title = built ? `${p.name}: Discord Phoenix eklentisi` : `${p.name} ve Discord Phoenix`;
    if (p.status === "replaced") return { title, description: fit(head(`Discord Phoenix'te ${p.name}`), ["Ayrı bir eklenti gerekmez, bunu PhoeCord veya Discord zaten yapıyor."]) };
    if (!built) return { title, description: fit(`Discord Phoenix için ${p.name}: PhoeCord'da bu eklenti yok.`, does ? [`Ne yapar: ${does}.`] : []) };
    return {
      title,
      description: fit(head(`Discord Phoenix için ${p.name}`), [
        p.status === "partial" ? "Bir kısmı çalışıyor." : `${p.since} sürümünden beri PhoeCord'da, ücretsiz.`,
        only ? "Baştan açık gelir." : "Varsayılan olarak kapalı.",
        ...(p.layer === "network" ? ["Normal Discord'da da çalışır."] : []),
      ]),
    };
  }
  const title = built ? `${p.name} for Discord Phoenix` : `${p.name} and Discord Phoenix`;
  if (p.status === "replaced") return { title, description: fit(head(`${p.name} in Discord Phoenix`), ["No plugin needed, PhoeCord or Discord does this itself."]) };
  if (!built) return { title, description: fit(`${p.name} for Discord Phoenix: PhoeCord does not have this plugin.`, does ? [`What it does: ${does}.`] : []) };
  return {
    title,
    description: fit(head(`${p.name} for Discord Phoenix`), [
      p.status === "partial" ? "Works in part." : `Free, in PhoeCord since ${p.since}.`,
      only ? "On from the start." : "Off by default.",
      ...(p.layer === "network" ? ["Works in the ordinary Discord too."] : []),
    ]),
  };
}

// Resolved from the working directory (site/), which holds for `astro build` and `npm test`;
// import.meta.url would point into the bundle at build time.
const PLUGINS_MD = resolve(process.cwd(), "../docs/PLUGINS.md");

export function loadPlugins(): Plugin[] {
  return parsePluginsMd(readFileSync(PLUGINS_MD, "utf8"));
}

/**
 * A note's relative links (`[plan](phase-3/ai/plan.md)`, relative to docs/) made absolute
 * against `docsBase` (the repository's docs/ folder on GitHub), so they work on the site.
 */
export function absoluteLinks(md: string, docsBase: string): string {
  return md.replace(/\]\((?!https?:\/\/|\/|#)([^)\s]+)\)/g, (_m, href: string) => `](${docsBase}/${href})`);
}
