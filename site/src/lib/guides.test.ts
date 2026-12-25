// The guides exist in all their languages with the same parts, name only buttons and plugins that
// exist, and link only to pages that do.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { CHECKED, GUIDES, GUIDE_WORDS, guidePath, type Guide, type GuideBlock } from "./guides/index.ts";
import { LANGS, t } from "../i18n.ts";
import { guideSchema } from "./guides/schema.ts";
import { FAQ } from "./faq.ts";
import { wikiPages, wikiPath } from "./wiki/index.ts";
import { page } from "./links.ts";
import { loadPlugins, searchText } from "./plugins.ts";
import { appText, pluginText, withAppText } from "./ui.ts";
import { STABLE } from "./builds.ts";

const shape = (b: GuideBlock): string => {
  const [kind, v] = Object.entries(b)[0];
  if (kind === "table") return `table${v.head.length}x${v.rows.length}`;
  if (kind === "plugins") return v.map((p: { name: string }) => p.name).join();
  if (kind === "matches") return v.map((m: { theirs: string; ours: string[] }) => `${m.theirs}:${m.ours}`).join();
  return Array.isArray(v) ? `${kind}${v.length}` : kind;
};
const outline = (g: Guide) => [g.slug, g.questions.length, g.sections.map((s) => [!!s.howto, s.blocks.map(shape)])];

test("every guide exists in every language, with the same parts and a picture", () => {
  assert.ok(GUIDES.en.length >= 6);
  for (const lang of LANGS) {
    assert.deepEqual(GUIDES[lang].map(outline), GUIDES.en.map(outline), lang);
    for (const g of GUIDES[lang]) assert.ok(existsSync(`public/og/${lang}/${g.slug}.png`), `${lang}/${g.slug}: run scripts/og.mjs`);
  }
});

test("titles and descriptions fit a search result", () => {
  for (const lang of LANGS) {
    for (const g of GUIDES[lang]) {
      assert.ok(g.title.length <= 60, g.title);
      assert.ok(g.description.length >= 70 && g.description.length <= 165, `${g.description.length}: ${g.description}`);
    }
  }
});

test("the names of buttons come from the app, in the page's language", () => {
  assert.equal(withAppText("en", "**{gui-install-action}**"), "**Install PhoeCord**");
  assert.equal(withAppText("tr", "{gui-phoenix-install-action|Stable}"), "Discord Phoenix Stable sürümünü kur");
  assert.throws(() => appText("en", "no-such-button"));
  for (const lang of LANGS) {
    // JSON.stringify hands every string of the guides to the replacer; an unknown key throws.
    JSON.stringify(GUIDES[lang], (_k, v) => {
      if (typeof v === "string") assert.doesNotMatch(withAppText(lang, v), /\{\S|\S\}/, v);
      return v;
    });
  }
});

test("every plugin a guide names has a page and a line in the page's language", () => {
  const names = new Set(loadPlugins().map((p) => p.name));
  for (const lang of LANGS) {
    for (const b of GUIDES[lang].flatMap((g) => g.sections.flatMap((s) => s.blocks))) {
      const used = "plugins" in b ? b.plugins.map((p) => p.name) : "matches" in b ? b.matches.flatMap((m) => m.ours) : [];
      for (const n of used) {
        assert.ok(names.has(n), n);
        assert.ok(pluginText(lang, n), `${n} (${lang})`);
      }
    }
  }
});

test("links in the guides, the FAQ and the wiki lead to pages and sections that exist", () => {
  /** Every page and the anchors on it; `null` where this test does not know them (check-dist.mjs does). */
  const pages = new Map<string, Set<string> | null>();
  for (const l of LANGS) {
    for (const p of ["/", "/plugins", "/download", "/credits", "/about", "/badge"]) pages.set(page(t(l).prefix + p), null);
    for (const p of loadPlugins()) pages.set(page(`${t(l).prefix}/plugins/${p.slug}`), new Set());
    pages.set(page(guidePath(l)), new Set(["faq", ...FAQ[l].flatMap((c) => [c.id, ...c.items.map((i) => i.id)])]));
    for (const g of GUIDES[l]) pages.set(page(guidePath(l, g.slug)), new Set());
    pages.set(page(wikiPath(l)), new Set(["install", ...wikiPages(l).flatMap((w) => [w.slug, ...w.sections.map((s) => s.id)])]));
  }
  for (const l of LANGS) {
    for (const [where, content] of Object.entries({ guides: GUIDES[l], faq: FAQ[l], wiki: wikiPages(l) })) {
      for (const [, href] of JSON.stringify(content).matchAll(/\]\(([/#][^)\s]*)\)/g)) {
        const [path, id] = page(href).split("#");
        const ids = pages.get(path);
        assert.ok(ids !== undefined, `${where} (${l}): ${href}`);
        if (id && ids) assert.ok(ids.has(id), `${where} (${l}): ${href}`);
      }
    }
  }
});

test("each language links to its own pages", () => {
  for (const lang of LANGS) {
    for (const [, href] of JSON.stringify(GUIDES[lang]).matchAll(/\]\((\/[^)\s]*)\)/g)) assert.equal(/^\/(ru|tr)\//.exec(href)?.[1] ?? "en", lang, href);
  }
});

test("the note about Discord's Terms is the FAQ's own sentence", () => {
  for (const lang of LANGS) {
    assert.ok(FAQ[lang].some((c) => c.items.some((i) => i.a.startsWith(GUIDE_WORDS[lang].note))), lang);
  }
});

test("the version a guide was checked against is the one its text names", () => {
  assert.match(readFileSync("../docs/CHANGELOG.md", "utf8"), new RegExp(`^## \\[${CHECKED.version.replaceAll(".", "\\.")}\\] - `, "m"));
  for (const lang of LANGS) {
    const text = JSON.stringify(GUIDES[lang]);
    for (const [, v] of text.matchAll(/PhoeCord (1\.\d+\.\d+)/g)) assert.equal(v, CHECKED.version, lang);
    assert.ok(text.includes(STABLE));
    assert.ok(GUIDE_WORDS[lang].checked.includes(CHECKED.date.slice(0, 4)));
  }
});

test("plain writing: no long dashes", () => {
  for (const lang of LANGS) assert.doesNotMatch(JSON.stringify([GUIDES[lang], GUIDE_WORDS[lang]]), /[—–]/, lang);
});

test("steps and questions become structured data without formatting", () => {
  for (const lang of LANGS) {
    for (const g of GUIDES[lang]) {
      const nodes = guideSchema(g, lang, new URL("https://phoecord.dev")) as { "@type": string }[];
      assert.ok(nodes.some((n) => n["@type"] === "HowTo"), g.slug);
      assert.ok(nodes.some((n) => n["@type"] === "FAQPage"), g.slug);
      assert.doesNotMatch(JSON.stringify(nodes), /\*\*|\]\(|\{gui/, g.slug);
    }
  }
});

test("a plugin's search text says what it does and whether PhoeCord has it", () => {
  const all = loadPlugins();
  const by = (n: string) => all.find((p) => p.name === n)!;
  assert.match(searchText(by("ClearURLs"), "Clean links", "en").description, /^ClearURLs for Discord Phoenix: Clean links\. Free, in PhoeCord since 1\.0\.0\. Off by default\./);
  assert.match(searchText(by("NoTrack"), "Block analytics", "en").description, /On from the start/);
  assert.match(searchText(by("ConsoleJanitor"), "Silence", "en").description, /does not have this plugin/);
  for (const lang of LANGS) {
    for (const p of all) {
      const { description } = searchText(p, pluginText(lang, p.name) ?? (lang === "en" ? p.description : null), lang);
      assert.ok(description.length <= 162 && description.length > 40, `${description.length}: ${description}`);
    }
  }
});
