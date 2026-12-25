// The FAQ, the wiki and the site's words exist in every language: the same questions and sections, in
// the same order, with the same links and versions, and links between sections that lead somewhere.
import { test } from "node:test";
import assert from "node:assert/strict";
import { LANGS, t, type Lang } from "../i18n.ts";
import { FOUNDER_ROLE, HELPED, OTHERS, TEAM, THANKS } from "./credits.ts";
import { FAQ } from "./faq.ts";
import { fold } from "./fold.ts";
import { WIKI } from "./wiki.ts";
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
const facts = (text: string) => [...new Set(text.replaceAll("\\\\", "\\").match(/`[\w.:/~%\\*-]+`|\d+(?:\.\d+){1,2}|--[a-z-]+|https?:\/\/[^\s)"`]+/g))].sort();

test("the FAQ has the same questions, links and versions in every language", () => {
  for (const lang of LANGS) {
    assert.deepEqual(FAQ[lang].map((c) => [c.id, c.items.length]), FAQ.en.map((c) => [c.id, c.items.length]), lang);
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

test("the wiki has the same sections, blocks, links and versions in every language", () => {
  const of = (lang: Lang) => WIKI[lang].map((g) => g.sections.map((s) => [s.id, s.blocks.map(shape)]));
  for (const lang of LANGS) {
    assert.deepEqual(of(lang), of("en"), lang);
    WIKI[lang].forEach((g, i) => g.sections.forEach((s, j) => s.blocks.forEach((b, k) => {
      const en = WIKI.en[i].sections[j].blocks[k];
      assert.deepEqual(links(JSON.stringify(b)), links(JSON.stringify(en)), `${lang}: links of ${s.id}, block ${k + 1}`);
      assert.deepEqual(facts(JSON.stringify(b)), facts(JSON.stringify(en)), `${lang}: ${s.id}, block ${k + 1}`);
    })));
  }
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
    for (const [, href] of JSON.stringify([FAQ[lang], WIKI[lang]]).matchAll(/\]\((\/[^)\s]*)\)/g)) {
      assert.equal(/^\/(ru|tr)\//.exec(href)?.[1] ?? "en", lang, href);
    }
  }
});

test("the Turkish text has no long dashes and says sen", () => {
  const text = JSON.stringify([t("tr"), FAQ.tr, WIKI.tr, TEAM.map((m) => m.area.tr)]);
  const found = (re: RegExp) => [...text.matchAll(re)].map((m) => m[0]);
  assert.deepEqual(found(/.{0,40}[—–]/g), []);
  // "-niz" and "siz": the polite form. \b does not know Turkish letters, so the ends are written out.
  assert.deepEqual(found(/.{0,20}[ıiuü]n[ıiuü]z(?![a-zçğıöşü])|(?<![a-zçğıöşü'])siz(?:in|e|i|den|de)?(?![a-zçğıöşü])/gi), []);
});

test("a search finds Turkish words whatever keyboard they were typed on", () => {
  for (const typed of ["indir", "İNDİR", "İndir", "INDIR", "ındır"]) assert.equal(fold(typed), "indir");
  assert.equal(fold("Çıkartma ğüşö"), "cikartma guso");
});

test("links inside the wiki name a section of it", () => {
  for (const lang of LANGS) {
    const ids = new Set(WIKI[lang].flatMap((g) => g.sections.map((s) => s.id)));
    const used = [...JSON.stringify(WIKI[lang]).matchAll(/\]\(#([^)]+)\)/g)].map((m) => m[1]);
    assert.deepEqual(used.filter((id) => !ids.has(id)), [], lang);
  }
});

test("a link to a section is made a link", () => {
  assert.equal(inline("[Install](#install)"), '<a href="#install">Install</a>');
});

test("the supported builds are listed in every language", () => {
  assert.equal(list(["1", "2", "3"], "en"), "1, 2 and 3");
  assert.equal(list(["1", "2"], "ru"), "1 и 2");
  assert.equal(list(["1", "2"], "tr"), "1 ve 2");
  for (const lang of LANGS) {
    for (const page of [JSON.stringify(FAQ[lang]), JSON.stringify(WIKI[lang])]) {
      for (const b of [STABLE, ...STABLE_OLDER, ...CANARY, ...MACOS]) assert.ok(page.includes(b), `${b} (${lang})`);
    }
  }
});
