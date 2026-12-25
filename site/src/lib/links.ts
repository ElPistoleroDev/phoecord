// Pages are folders on GitHub Pages: `/plugins` answers 301 to `/plugins/`. Every link and canonical
// address names the final one, so no click pays for a redirect and search engines see one address.

/** A site path with its closing slash, before any `?query` or `#anchor`: `/wiki#build` → `/wiki/#build`. */
export function page(path: string): string {
  // The wiki is one page: a topic of it is an anchor there, `/wiki/config` → `/wiki/#config`.
  const topic = /^((?:\/(?:ru|tr))?\/wiki)\/([a-z-]+)\/?(#.*)?$/.exec(path);
  if (topic) return `${topic[1]}/${topic[3] ?? `#${topic[2]}`}`;
  return path.replace(/^([^?#]*[^/?#])(?=[?#]|$)/, "$1/");
}
