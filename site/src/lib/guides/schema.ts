// A guide's structured data: its place on the site, its steps and its questions, all as on the page.
import type { SiteLang } from "../../i18n";
import { page } from "../links.ts";
import { breadcrumbs, faqPage, howTo } from "../schema.ts";
import { withAppText } from "../ui.ts";
import { GUIDE_WORDS, guidePath } from "./index.ts";
import type { Guide } from "./types.ts";

export function guideSchema(guide: Guide, lang: SiteLang, site: URL): object[] {
  const text = (s: string) => withAppText(lang, s);
  const url = (slug?: string) => new URL(page(guidePath(lang, slug)), site).href;
  const steps = guide.sections.flatMap((s) => {
    const list = s.howto && s.blocks.find((b) => "ol" in b);
    return list && "ol" in list ? [howTo(`${guide.title}: ${s.title}`, list.ol.map(text), lang)] : [];
  });
  return [
    breadcrumbs([{ name: GUIDE_WORDS[lang].title, url: url() }, { name: guide.title, url: url(guide.slug) }]),
    ...steps,
    faqPage(guide.questions.map((q) => ({ q: text(q.q), a: text(q.a) })), lang),
  ];
}
