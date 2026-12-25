// sitemap.xml: every page in every language it has, found from the pages folder at build time. The old
// /faq addresses only lead on to /guides, so they are not in it.
import type { APIRoute } from "astro";
import { LANGS, t } from "../i18n";
import { page } from "../lib/links";
import { GUIDES, guidePath } from "../lib/guides/index";
import { loadPlugins } from "../lib/plugins";
import { PAGES, wikiPath } from "../lib/wiki/index";

export const GET: APIRoute = ({ site }) => {
  const base = site ?? new URL("https://phoecord.dev");
  const files = Object.keys(import.meta.glob("./**/*.astro")).filter(
    (f) => !f.includes("[") && !f.includes("404") && !f.endsWith("/faq.astro"),
  );
  const paths = files
    .map((f) => f.slice(1).replace(/\.astro$/, "").replace(/\/index$/, "/"))
    .concat(loadPlugins().flatMap((p) => LANGS.map((l) => `${t(l).prefix}/plugins/${p.slug}`)))
    .concat(LANGS.flatMap((l) => GUIDES[l].map((g) => guidePath(l, g.slug))))
    .concat(LANGS.flatMap((l) => PAGES.map((p) => wikiPath(l, p.slug))))
    .sort();
  const urls = paths.map((p) => `  <url><loc>${new URL(page(p), base).href}</loc></url>`).join("\n");
  const xml = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`;
  return new Response(xml, { headers: { "Content-Type": "application/xml" } });
};
