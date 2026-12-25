// Structured data (schema.org JSON-LD) for every page: who PhoeCord's authors are.
// The people come from TEAM in credits.ts, the one list the credits page and README follow.

import { TEAM } from "./credits.ts";
import { REPO } from "./release.ts";
import { plain } from "./richtext.ts";

const SITE = "https://phoecord.dev";
const DISCORD_INVITE = "https://discord.gg/dV3pVd2aDY";

/** The GitHub profile of a member, if they have one. */
export function githubOf(m: { links: { label: string; href: string }[] }): string | undefined {
  return m.links.find((l) => l.label === "GitHub")?.href;
}

/** The path of pages above this one, as search results show it. */
export function breadcrumbs(items: { name: string; url: string }[]) {
  return {
    "@type": "BreadcrumbList",
    itemListElement: items.map((i, n) => ({ "@type": "ListItem", position: n + 1, name: i.name, item: i.url })),
  };
}

/** Questions and their answers, as the page shows them. */
export function faqPage(items: { q: string; a: string }[], lang: string) {
  return {
    "@type": "FAQPage",
    inLanguage: lang,
    mainEntity: items.map((i) => ({
      "@type": "Question",
      name: plain(i.q),
      acceptedAnswer: { "@type": "Answer", text: plain(i.a) },
    })),
  };
}

/** Steps to follow, as the page lists them. */
export function howTo(name: string, steps: string[], lang: string) {
  return {
    "@type": "HowTo",
    inLanguage: lang,
    name,
    step: steps.map((s, n) => ({ "@type": "HowToStep", position: n + 1, text: plain(s) })),
  };
}

/** The site's own nodes, then the page's (`extra`). */
export function structuredData(version?: string | null, extra: object[] = []) {
  // Members without a public profile stay off the machine-readable list.
  const people = TEAM.flatMap((m) => {
    const url = githubOf(m);
    return url ? [{ "@type": "Person", name: m.name, url, sameAs: [url] }] : [];
  });
  const founder = people[0];
  const org = {
    "@type": "Organization",
    "@id": `${SITE}/#org`,
    name: "PhoeCord",
    url: SITE,
    logo: `${SITE}/favicon.svg`,
    sameAs: [REPO, DISCORD_INVITE],
    founder,
    member: people,
  };
  const team = {
    "@type": "Organization",
    "@id": `${SITE}/#team`,
    name: "PhoeCord team",
    url: `${SITE}/credits/`,
    parentOrganization: { "@id": `${SITE}/#org` },
    member: people,
  };
  const app = {
    "@type": "SoftwareApplication",
    "@id": `${SITE}/#app`,
    name: "PhoeCord",
    url: SITE,
    applicationCategory: "CommunicationApplication",
    operatingSystem: "Windows, macOS, Linux",
    license: "https://www.gnu.org/licenses/gpl-3.0.html",
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    downloadUrl: `${SITE}/download/`,
    ...(version ? { softwareVersion: version.replace(/^v/, "") } : {}),
    author: { "@id": `${SITE}/#team` },
    publisher: { "@id": `${SITE}/#org` },
    contributor: people,
  };
  return { "@context": "https://schema.org", "@graph": [org, team, app, ...extra] };
}
