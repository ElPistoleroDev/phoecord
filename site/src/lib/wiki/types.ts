// The wiki is written once per fact, in three languages side by side: a text is `[en, ru, tr]`, and
// what is the same everywhere (a command, a path) is one string. So the languages cannot drift apart
// in shape; content.test.ts holds the links, versions and commands inside the texts together.
import type { Lang } from "../../i18n";
import type { Block } from "../richtext.ts";

export const REPO = "https://github.com/Nanda070/phoecord";
export const DOCS = `${REPO}/blob/main/docs`;
export const DC = "https://discord.gg/dV3pVd2aDY";

/** English, Russian, Turkish; or one text for all three. */
export type T = string | [en: string, ru: string, tr: string];

export type TBlock =
  | { p: T } | { note: T } | { code: T }
  | { ul: T[] } | { ol: T[] }
  | { table: { head: T[]; rows: T[][] } }
  /** Built at build time from the code or the app's own texts. */
  | ((lang: Lang) => Block);

export interface TSection { id: string; title: T; blocks: TBlock[] }

export interface TPage {
  /** The address: `/wiki/<slug>/`. */
  slug: string;
  group: GroupId;
  /** The page's h1; `short` is its name in the contents. */
  title: T;
  short?: T;
  /** Under the title and in the wiki's index. */
  lead: T;
  /** For search engines, 70 to 165 characters. */
  description: T;
  sections: TSection[];
}

export type GroupId = "start" | "use" | "reference" | "inside" | "developers";

/** A page in one language, ready to draw. */
export interface Section { id: string; title: string; blocks: Block[] }
export interface Page { slug: string; group: GroupId; title: string; short: string; lead: string; description: string; sections: Section[] }
