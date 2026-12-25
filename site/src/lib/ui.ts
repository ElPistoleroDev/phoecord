// The app's own words, read at build time from crates/phoecord-i18n: a guide writes
// `{gui-install-action}` and the page shows the button's name as the app has it in that language,
// so a renamed button never leaves a guide behind. `{gui-open-action|Discord}` fills in the
// message's variable.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import type { Lang } from "../i18n";
import { idKey, parseFtl, pluginFtl } from "./settings.ts";

const cache = new Map<Lang, Map<string, string>>();

function strings(lang: Lang): Map<string, string> {
  if (!cache.has(lang)) {
    const file = resolve(process.cwd(), `../crates/phoecord-i18n/i18n/${lang}/main.ftl`);
    cache.set(lang, parseFtl(readFileSync(file, "utf8")));
  }
  return cache.get(lang)!;
}

/** The app's text for `key` in `lang`. A key the app does not have stops the build. */
export function appText(lang: Lang, key: string, value = ""): string {
  const text = strings(lang).get(key);
  if (text === undefined) throw new Error(`crates/phoecord-i18n/i18n/${lang}/main.ftl has no "${key}"`);
  return text.replace(/\{\s*\$[\w-]+\s*\}/g, value).trim();
}

/** `text` with every `{key}` and `{key|value}` replaced by the app's words. */
export function withAppText(lang: Lang, text: string): string {
  return text.replace(/\{([a-z][\w-]*)(?:\|([^{}]*))?\}/g, (_m, key: string, value?: string) => appText(lang, key, value));
}

const descriptions = new Map<Lang, Map<string, string>>();

/**
 * What the app says about a plugin in `lang` (`plugin-desc-<id>`), or null when it has no line. The
 * "(Phoenix)" some end with is left out: these pages are about Phoenix.
 */
export function pluginText(lang: Lang, name: string): string | null {
  if (!descriptions.has(lang)) {
    const own = [...strings(lang)].filter(([k]) => k.startsWith("plugin-desc-"));
    descriptions.set(lang, new Map(own.map(([k, v]) => [idKey(k.slice("plugin-desc-".length)), v.replace(/\s*\(Phoenix\)$/, "")])));
  }
  return descriptions.get(lang)!.get(idKey(name)) ?? null;
}

/** A message of the plugin's own `.ftl` in `lang`: the name of its menu entry, for example. */
export function pluginWord(name: string, key: string, lang: Lang): string {
  const text = pluginFtl(name, lang)?.get(key) ?? pluginFtl(name, "en")?.get(key);
  if (text === undefined) throw new Error(`crates/phoecord-plugins/i18n: ${name} has no "${key}"`);
  // An emoji in front of a button's name is its icon.
  return text.replace(/^[^\p{L}\p{N}"]+/u, "").replace(/\s*[›:]\s*$/, "").trim();
}
