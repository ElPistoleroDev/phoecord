// The `/phoecord` commands, read at build time from the plugins' code: the command's name, the
// plugin it belongs to and its options. What each does is written in plugin-help/slash-words.ts.
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

export interface Slash { name: string; module: string; options: { name: string; required: boolean }[] }

const SRC = resolve(process.cwd(), "../crates/phoecord-plugins/src");

/** The commands one source file defines. */
export function parseCommands(rs: string, module: string): Slash[] {
  const code = rs.split(/\n(?:#\[cfg\(test\)\]\n)?mod tests \{/)[0].replace(/^\s*\/\/.*$/gm, "");
  const found: Slash[] = [];
  const constant = (name: string) => new RegExp(`const ${name}: &str = "([\\w-]+)"`).exec(code)?.[1];
  const starts = [
    ...code.matchAll(/(?:FnCmd::new|kept_answer)\(\s*[\w:]+,\s*(?:"([\w-]+)"|(\w+))/g),
    ...code.matchAll(/impl Subcommand for \w+Cmd \{\s*(?:fn plugin_id\(&self\)[^}]*\}\s*)?fn name\(&self\)[^{]*\{\s*"([\w-]+)"/g),
  ];
  for (const m of starts) {
    // Its options go on until the command is boxed, or another begins.
    const name = m[1] ?? constant(m[2]);
    if (!name) continue;
    const rest = code.slice(m.index! + m[0].length);
    const end = rest.search(/\.boxed\(\)|FnCmd::new\(|kept_answer\(|\n\}\n/);
    const body = end < 0 ? rest : rest.slice(0, end);
    found.push({
      name, module,
      options: [...body.matchAll(/\.option(?:_\w+)?\(\s*"([\w-]+)",[\s\S]*?,\s*(true|false),?\s*\)/g)].map((o) => ({ name: o[1], required: o[2] === "true" })),
    });
  }
  return found;
}

/** Only on Android, where the settings page has no place to type: these pages are about the desktop. */
const ANDROID_ONLY = ["blockword", "clienttheme", "keyword"];

let cache: Slash[] | null = null;

export function slashCommands(): Slash[] {
  return (cache ??= readdirSync(SRC, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile() && f.name.endsWith(".rs") && f.name !== "tests.rs" && f.name !== "custom_rpc.rs")
    .flatMap((f) => {
      const module = f.name === "mod.rs" ? f.parentPath.split(/[\\/]/).pop()! : f.name.replace(/\.rs$/, "");
      return parseCommands(readFileSync(join(f.parentPath, f.name), "utf8"), module);
    })
    .filter((c) => !ANDROID_ONLY.includes(c.name))
    .sort((a, b) => a.name.localeCompare(b.name)));
}
