// The FAQ, the wiki and the site's words exist in every language: the same questions and sections, in
// the same order, with the same links and versions, and links between sections that lead somewhere.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { LANGS, t, type Lang } from "../i18n.ts";
import { FOUNDER_ROLE, HELPED, OTHERS, TEAM, THANKS } from "./credits.ts";
import { FAQ } from "./faq.ts";
import { fold } from "./fold.ts";
import { MOVED, PAGES, wikiPages } from "./wiki/index.ts";
import { GUIDES } from "./guides/index.ts";
import { CLI, NOT_SHOWN, OPTIONS } from "./wiki/commands.ts";
import { loadPlugins } from "./plugins.ts";
import { inline, type Block } from "./richtext.ts";
import { CANARY, MACOS, STABLE, STABLE_OLDER, list } from "./builds.ts";

/** A block's kind and size: `ul3`, `table2x4`. */
const shape = (b: Block): string => {
  if ("ul" in b) return `ul${b.ul.length}`;
  if ("ol" in b) return `ol${b.ol.length}`;
  if ("table" in b) return `table${b.table.head.length}x${b.table.rows.length}`;
  return Object.keys(b)[0];
};

/** A text's links with the language left out, so the same link is equal in every language. */
const links = (text: string) => [...text.matchAll(/\]\(([^)\s]+)\)/g)].map((m) => m[1].replace(/^\/(ru|tr)(?=\/)/, "")).sort();
/** The versions, builds and commands a text names: facts, so they are equal in every language too. */
const facts = (text: string) => [...new Set(text.replaceAll("\\\\", "\\").match(/`[\w.:/~%\\*-]+`|\d+(?:\.\d+){1,2}|--[a-z-]+|https?:\/\/[^\s)"`]+/g))]
  // `http://host:port`: words, translated.
  .filter((f) => !/\/\/host|[^\x00-\x7f]/.test(f)).sort();

test("the FAQ has the same questions, links and versions in every language", () => {
  for (const lang of LANGS) {
    assert.deepEqual(FAQ[lang].map((c) => [c.id, c.items.map((i) => i.id)]), FAQ.en.map((c) => [c.id, c.items.map((i) => i.id)]), lang);
    FAQ[lang].forEach((c, i) => {
      assert.ok(c.title, `${lang}: ${c.id} has no title`);
      c.items.forEach((item, n) => {
        const en = FAQ.en[i].items[n];
        assert.ok(item.q && item.a, `${lang}: "${en.q}" is empty`);
        assert.deepEqual(links(item.a), links(en.a), `${lang}: links of "${en.q}"`);
        assert.deepEqual(facts(item.a), facts(en.a), `${lang}: "${en.q}"`);
      });
    });
  }
});

test("every question has an address of its own, and the old ones are still there", () => {
  const ids = [...FAQ.en.map((c) => c.id), ...FAQ.en.flatMap((c) => c.items.map((i) => i.id)), "faq"];
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ids) assert.match(id, /^[a-z][a-z0-9-]*$/);
  // The topics had these addresses on /faq; released PhoeCord links to /faq#using.
  assert.deepEqual(FAQ.en.map((c) => c.id), ["basics", "safety", "install", "using", "problems", "plugins"]);
  assert.equal(FAQ.en.find((c) => c.id === "using")!.items[0].id, "get-phoenix");
});

test("the wiki has the same pages, sections, blocks, links and versions in every language", () => {
  const of = (lang: Lang) => wikiPages(lang).map((p) => [p.slug, p.sections.map((s) => [s.id, s.blocks.map(shape)])]);
  for (const lang of LANGS) {
    assert.deepEqual(of(lang), of("en"), lang);
    wikiPages(lang).forEach((p, i) => p.sections.forEach((s, j) => s.blocks.forEach((b, k) => {
      const en = wikiPages("en")[i].sections[j].blocks[k];
      assert.deepEqual(links(JSON.stringify(b)), links(JSON.stringify(en)), `${lang}: links of ${p.slug}#${s.id}, block ${k + 1}`);
      // The lists of plugins are the app's own lines, each translated by itself.
      if (p.slug !== "plugins") assert.deepEqual(facts(JSON.stringify(b)), facts(JSON.stringify(en)), `${lang}: ${p.slug}#${s.id}, block ${k + 1}`);
    })));
  }
});

test("a wiki page has unique sections and a description for a search result", () => {
  assert.equal(new Set(PAGES.map((p) => p.slug)).size, PAGES.length);
  for (const lang of LANGS) {
    for (const p of wikiPages(lang)) {
      assert.equal(new Set(p.sections.map((s) => s.id)).size, p.sections.length, p.slug);
      assert.ok(p.description.length >= 70 && p.description.length <= 165, `${p.description.length}: ${p.description}`);
    }
  }
});

test("every section of the old one-page wiki leads somewhere that exists", () => {
  const old = ["overview", "quick-start", "requirements", "install", "launch", "bypass", "plugins-use", "settings-pages", "plugin-notes", "vencord-migration", "commands", "config", "themes", "how-it-works", "security", "data", "troubleshooting", "plugin-dev", "events", "rights", "publishing", "porting", "build", "contributing", "releases", "glossary"];
  assert.deepEqual(Object.keys(MOVED).sort(), old.sort());
  for (const to of Object.values(MOVED)) {
    const [path, id] = to.split("#");
    const slug = path.split("/")[2];
    if (path.startsWith("/guides/")) assert.ok(GUIDES.en.some((g) => g.slug === slug), to);
    else {
      const page = wikiPages("en").find((p) => p.slug === slug);
      assert.ok(page && (!id || page.sections.some((s) => s.id === id)), to);
    }
  }
});

test("the wiki lists every plugin PhoeCord has, once", () => {
  const built = loadPlugins().filter((p) => p.status === "done" || p.status === "partial").map((p) => p.name).sort();
  for (const lang of LANGS) {
    const lists = wikiPages(lang).find((p) => p.slug === "plugins")!;
    // A list's own entries start with the plugin's link.
    const named = lists.sections.flatMap((s) => s.blocks.flatMap((b) => ("table" in b ? b.table.rows.flatMap((r) => /^\[(\w+)\]\(\/(?:\w\w\/)?plugins\//.exec(r[0])?.[1] ?? []) : [])));
    assert.deepEqual([...named].sort(), built, lang);
  }
});

test("the wiki shows every command and option of phoecord", () => {
  const ftl = readFileSync("../crates/phoecord-i18n/i18n/en/main.ftl", "utf8");
  const shown = JSON.stringify([CLI, OPTIONS, NOT_SHOWN]);
  const missing = [...ftl.matchAll(/^((?:cmd|cli-arg)-[\w-]+) =/gm)].map((m) => m[1]).filter((k) => !new RegExp(`(?<![\\w-])${k}(?![\\w-])`).test(shown));
  assert.deepEqual(missing, []);
});

test("the site's words exist in every language", () => {
  /** Every text's place: `about.steps.0.title`. Plural forms differ by language, so they count as one. */
  const paths = (v: unknown, at = ""): string[] =>
    v && typeof v === "object" && at !== ".creditsPage.commits" ? Object.entries(v).flatMap(([k, x]) => paths(x, `${at}.${k}`)) : [at];
  const empty = (v: unknown): boolean => (v && typeof v === "object" ? Object.values(v).some(empty) : v === "" || v === undefined);
  for (const lang of LANGS) {
    assert.deepEqual(paths({ ...t(lang), prefix: "/" }), paths({ ...t("en"), prefix: "/" }), lang);
    assert.ok(!empty({ ...t(lang), prefix: "/" }), `${lang}: an empty text`);
    for (const text of [FOUNDER_ROLE, OTHERS, ...TEAM.flatMap((m) => [m.role, m.area]), ...THANKS.map((x) => x.text)]) assert.ok(text[lang], `${lang}: ${text.en}`);
    assert.equal(HELPED[lang].length, HELPED.en.length, lang);
  }
});

test("each language links to its own pages", () => {
  for (const lang of LANGS) {
    for (const [, href] of JSON.stringify([FAQ[lang], wikiPages(lang)]).matchAll(/\]\((\/[^)\s]*)\)/g)) {
      assert.equal(/^\/(ru|tr)\//.exec(href)?.[1] ?? "en", lang, href);
    }
  }
});

test("the Turkish text has no long dashes and says sen", () => {
  const text = JSON.stringify([t("tr"), FAQ.tr, GUIDES.tr, wikiPages("tr"), TEAM.map((m) => m.area.tr)]);
  const found = (re: RegExp) => [...text.matchAll(re)].map((m) => m[0]);
  assert.deepEqual(found(/.{0,40}[—–]/g), []);
  // "-niz" and "siz": the polite form. \b does not know Turkish letters, so the ends are written out.
  assert.deepEqual(found(/.{0,20}[ıiuü]n[ıiuü]z(?![a-zçğıöşü])|(?<![a-zçğıöşü'])siz(?:in|e|i|den|de)?(?![a-zçğıöşü])/gi), []);
});

test("a search finds Turkish words whatever keyboard they were typed on", () => {
  for (const typed of ["indir", "İNDİR", "İndir", "INDIR", "ındır"]) assert.equal(fold(typed), "indir");
  assert.equal(fold("Çıkartma ğüşö"), "cikartma guso");
});

test("a link to a section is made a link", () => {
  assert.equal(inline("[Install](#install)"), '<a href="#install">Install</a>');
});

test("the supported builds are listed in every language", () => {
  assert.equal(list(["1", "2", "3"], "en"), "1, 2 and 3");
  assert.equal(list(["1", "2"], "ru"), "1 и 2");
  assert.equal(list(["1", "2"], "tr"), "1 ve 2");
  for (const lang of LANGS) {
    for (const page of [JSON.stringify(FAQ[lang]), JSON.stringify(wikiPages(lang))]) {
      for (const b of [STABLE, ...STABLE_OLDER, ...CANARY, ...MACOS]) assert.ok(page.includes(b), `${b} (${lang})`);
    }
  }
});
