// Which plugins take effect only after Discord restarts, read at build time from the loader's own
// list (crates/phoecord-loader/src/ui/restart.rs), so the site says what the Plugins page says.
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pluginSource } from "./settings.ts";

/** `switch`: the on/off switch waits for a restart. `settings`: the settings do as well. */
export type Restart = "live" | "switch" | "settings";

const LOADER = resolve(process.cwd(), "../crates/phoecord-loader/src");

function loaderSource(module: string): string {
  const file = [`${module}.rs`, `${module}/mod.rs`].map((f) => resolve(LOADER, f)).find((f) => existsSync(f));
  return file ? readFileSync(file, "utf8") : "";
}

/** The text a constant of `src` holds, followed through `other_module::NAME` into the plugins. */
function constant(src: string, name: string, index?: number): string | null {
  const m = new RegExp(`const ${name}:[^=]*=\\s*([^;]+);`).exec(src);
  if (!m) return null;
  const value = index === undefined ? m[1].trim() : (m[1].match(/[^[\],\s]+/g)?.[index] ?? "");
  const text = /^"([^"]+)"$/.exec(value);
  if (text) return text[1];
  const path = value.split("::");
  const last = path.pop()!;
  let module = path.pop() ?? "";
  if (!module) module = new RegExp(`phoecord_plugins::(\\w+)::(?:\\{[^}]*\\b)?${last}\\b`).exec(src)?.[1] ?? "";
  module = new RegExp(`(\\w+)(?:::\\{self)? as ${module}\\b`).exec(src)?.[1] ?? module;
  return constant(pluginSource(module), last);
}

/** The ids of one of restart.rs's lists. */
export function listOf(rs: string, name: string): string[] {
  const at = rs.indexOf(`const ${name}:`);
  const from = rs.indexOf("&[", rs.indexOf("=", at)) + 2;
  const body = rs.slice(from, rs.indexOf("];", from)).replace(/\/\/.*$/gm, "");
  return body.split(",").map((s) => s.trim()).filter(Boolean).map((item) => {
    const text = /^"([^"]+)"$/.exec(item);
    if (text) return text[1];
    const m = /^((?:\w+::)*)(\w+)(?:\[(\d+)\])?$/.exec(item);
    if (!m) throw new Error(`restart.rs: ${item} is not read`);
    const path = m[1].split("::").filter((p) => p && p !== "crate");
    const src =
      path[0] === "phoecord_plugins" ? pluginSource(path.slice(1).join("/"))
      : path[0] === "super" ? loaderSource(["ui", ...path.slice(1)].join("/"))
      : loaderSource(path.join("/")) || loaderSource(["hooks", ...path].join("/"));
    const id = constant(src, m[2], m[3] === undefined ? undefined : Number(m[3]));
    if (!id) throw new Error(`restart.rs: ${item} is not found`);
    return id;
  });
}

let lists: { start: Set<string>; settings: Set<string> } | null = null;

/** What plugin `id` needs a restart of Discord for. */
export function restartOf(id: string): Restart {
  if (!lists) {
    const rs = loaderSource("ui/restart");
    lists = { start: new Set(listOf(rs, "AT_START")), settings: new Set(listOf(rs, "SETTINGS_AT_START")) };
  }
  return lists.settings.has(id) ? "settings" : lists.start.has(id) ? "switch" : "live";
}
