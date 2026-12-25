import type { Block } from "../richtext.ts";

/** A guide's blocks: the wiki's, plus two tables whose state column comes from docs/PLUGINS.md. */
export type GuideBlock =
  | Block
  /** Plugins of the same name: what each does (the app's words), its state, and a note. */
  | { plugins: { name: string; note?: string }[] }
  /** Another mod's plugin, and what does its job here. */
  | { matches: { theirs: string; ours: string[]; note?: string }[] };

export interface GuideSection {
  title: string;
  /** The section is a set of steps to follow: its list becomes HowTo data for search engines. */
  howto?: boolean;
  blocks: GuideBlock[];
}

export interface Guide {
  slug: string;
  /** The page's h1 and the start of its title. */
  title: string;
  /** For search results: one or two sentences, 70 to 160 characters. */
  description: string;
  /** Under the title, and on the list of guides. */
  lead: string;
  sections: GuideSection[];
  questions: { q: string; a: string }[];
}
