// Runs after `astro build` on the finished pages: every link inside the site leads to a page and an
// anchor that exist, every page has its own title and description, one h1, an address that names
// itself, twins that name it back, a picture that exists, valid structured data, and a line in
// sitemap.xml. A mistake stops the build, so it cannot reach the site.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";

const DIST = "dist";
const SITE = "https://phoecord.dev";
const errors = [];
const pages = new Map();
const decode = (s) => s.replace(/&#38;|&amp;/g, "&").replace(/&#39;/g, "'").replace(/&quot;|&#34;/g, '"').replace(/&lt;/g, "<").replace(/&gt;/g, ">");

for (const f of readdirSync(DIST, { recursive: true, withFileTypes: true })) {
  if (!f.isFile() || !f.name.endsWith(".html")) continue;
  const file = relative(DIST, join(f.parentPath, f.name)).replaceAll("\\", "/");
  const html = readFileSync(join(DIST, file), "utf8");
  const one = (re) => decode(re.exec(html)?.[1] ?? "");
  pages.set(`/${file.replace(/index\.html$/, "")}`, {
    html,
    ids: new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => decode(m[1]))),
    lang: one(/<html lang="([^"]*)"/),
    title: one(/<title>([^<]*)<\/title>/),
    description: one(/<meta name="description" content="([^"]*)"/),
    canonical: one(/<link rel="canonical" href="([^"]*)"/),
    twins: [...html.matchAll(/<link rel="alternate" hreflang="([^"]+)" href="([^"]+)"/g)].map((m) => [m[1], m[2]]),
    image: one(/<meta property="og:image" content="([^"]*)"/),
    /** An old address that only leads on: the page it names. */
    moved: one(/<meta name="phoecord-moved" content="([^"]*)"/),
    noindex: /<meta name="robots" content="noindex"/.test(html),
  });
}

const sitemap = new Set([...readFileSync(join(DIST, "sitemap.xml"), "utf8").matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]));
const seen = { title: new Map(), description: new Map() };

for (const [path, p] of pages) {
  const bad = (what) => errors.push(`${path}: ${what}`);
  for (const [, raw] of p.html.matchAll(/<a\b[^>]*?\shref="([^"]+)"/g)) {
    const href = decode(raw);
    if (/^(mailto:|https?:)/.test(href) && !href.startsWith(SITE)) continue;
    const url = new URL(href, SITE + path);
    const target = pages.get(url.pathname);
    const anchor = decodeURIComponent(url.hash.slice(1));
    if (!target && !existsSync(join(DIST, url.pathname))) bad(`the link ${href} leads nowhere`);
    else if (!target && !/\.\w+$/.test(url.pathname)) bad(`the link ${href} has no closing slash`);
    else if (target && anchor && anchor !== "top" && !target.ids.has(anchor)) bad(`${href}: no such section`);
  }
  const h1 = p.html.match(/<h1[\s>]/g)?.length ?? 0;
  if (h1 !== 1) bad(`${h1} h1 headings`);
  for (const [, json] of p.html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)) {
    try { JSON.parse(json); } catch { bad("broken structured data"); }
  }
  if (p.moved) {
    // Every old anchor it had is still an anchor where it leads.
    const to = pages.get(p.moved);
    if (!to) bad(`leads to ${p.moved}, which does not exist`);
    else for (const id of p.ids) if (!to.ids.has(id)) bad(`#${id} is not on ${p.moved}`);
    if (p.canonical !== SITE + p.moved) bad(`canonical address ${p.canonical}`);
    if (sitemap.has(SITE + path)) bad("an old address in sitemap.xml");
    continue;
  }
  if (!p.image.startsWith(SITE) || !existsSync(join(DIST, p.image.slice(SITE.length)))) bad(`no picture ${p.image}`);
  if (p.noindex) continue;
  for (const key of ["title", "description"]) {
    if (!p[key]) bad(`no ${key}`);
    else if (seen[key].has(p[key])) bad(`the same ${key} as ${seen[key].get(p[key])}`);
    else seen[key].set(p[key], path);
  }
  if (p.canonical !== SITE + path) bad(`canonical address ${p.canonical}`);
  if (!sitemap.has(SITE + path)) bad("not in sitemap.xml");
  const langs = p.twins.map(([l]) => l).sort().join();
  if (langs !== "en,ru,tr,x-default") bad(`its languages are ${langs}, not en, ru, tr and x-default`);
  if (p.lang !== (/^\/(ru|tr)\//.exec(path)?.[1] ?? "en")) bad(`<html lang="${p.lang}">`);
  for (const [lang, href] of p.twins) {
    const twin = pages.get(href.slice(SITE.length));
    if (!twin) bad(`its ${lang} version ${href} does not exist`);
    else if (!twin.twins.some(([, back]) => back === p.canonical)) bad(`${href} does not name it back`);
  }
}
for (const loc of sitemap) if (!pages.has(loc.slice(SITE.length))) errors.push(`sitemap.xml: ${loc} does not exist`);

if (errors.length) {
  console.error(`${errors.length} mistakes in the built site:\n${errors.map((e) => `  ${e}`).join("\n")}`);
  process.exit(1);
}
console.log(`${pages.size} pages checked: links, titles, descriptions, languages, sitemap.`);
