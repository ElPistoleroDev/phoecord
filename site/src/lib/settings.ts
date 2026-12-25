// Reads the built-in plugins' settings at build time from the same places the setup's settings
// tab does: the specs in crates/phoecord-plugins/src/settings.rs and their labels in the
// plugins' own i18n/<lang>/<id>.ftl. Nothing about a setting is written twice.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import type { Lang } from "../i18n";

export type SettingKind = "bool" | "number" | "text" | "choice" | "list";

export interface Setting {
  /** The key in the plugin's `config.toml` section. */
  key: string;
  kind: SettingKind;
  /** The default as written in `config.toml`, or null when the code computes it. */
  default: string | null;
  /** A choice's values when they are written out; empty when the code computes them. */
  options: string[];
  /** The label key in the plugin's `.ftl` (`setting-…`). */
  label: string;
  /** The lowest and the highest number it takes, where the code names them. */
  range?: [number, number];
}

type Value = string | number | boolean | Value[] | null;

/** A plugin's source file by its module's name (`voice_rejoin`), or empty when there is none. */
export type Sources = (module: string) => string;

/** The text from `at` (just after an opening bracket) to its closing one. */
function inside(src: string, at: number): string {
  let depth = 1;
  for (let i = at; i < src.length; i++) {
    if (src[i] === '"') while (++i < src.length && src[i] !== '"') if (src[i] === "\\") i++;
    if ("([{".includes(src[i])) depth++;
    else if (")]}".includes(src[i]) && --depth === 0) return src.slice(at, i);
  }
  return src.slice(at);
}

/** Splits arguments on the commas between them. */
function args(src: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let from = 0;
  for (let i = 0; i < src.length; i++) {
    if (src[i] === '"') while (++i < src.length && src[i] !== '"') if (src[i] === "\\") i++;
    if ("([{".includes(src[i])) depth++;
    else if (")]}".includes(src[i])) depth--;
    else if (src[i] === "," && depth === 0) {
      out.push(src.slice(from, i));
      from = i + 1;
    }
  }
  return [...out, src.slice(from)].map((s) => s.trim()).filter(Boolean);
}

/**
 * Reads the constants of the Rust source the settings are written with: literals, lists of them and
 * `const` names of the plugins' modules. Anything the code works out gives null, never a guess.
 */
class Reader {
  sources: Sources;
  constructor(sources: Sources) {
    this.sources = sources;
  }

  /** `uses` maps a short name to its module path (`KEEP` to `active_account_notifications::KEEP`). */
  value(raw: string, module = "", uses: Map<string, string> = new Map()): Value {
    let s = raw.trim().replace(/^&(?:mut )?/, "").trim();
    s = s.replace(/\s+as\s+\w+$/, "");
    if (s.startsWith('"')) {
      const m = /^"((?:[^"\\]|\\.)*)"\s*(?:\.(?:into|to_string|to_owned)\(\))?$/.exec(s);
      return m ? m[1].replace(/\\(.)/g, "$1") : null;
    }
    if (/^-?[0-9][0-9_.]*$/.test(s)) return Number(s.replace(/_/g, ""));
    if (s === "true" || s === "false") return s === "true";
    if (s === "String::new()") return "";
    if (/^(?:vec!\[\]|Vec::new\(\))$/.test(s)) return [];
    const wrap = /^(?:Val::\w+|i64::from|f64::from)\(/.exec(s);
    if (wrap) {
      const body = inside(s, wrap[0].length);
      return s.length === wrap[0].length + body.length + 1 ? this.value(body, module, uses) : null;
    }
    const list = /^(?:vec!)?\[/.exec(s);
    if (list) {
      const body = inside(s, list[0].length);
      if (!this.plainTail(s.slice(list[0].length + body.length + 1))) return null;
      const items = args(body).map((x) => this.value(x, module, uses));
      return items.includes(null) ? null : items;
    }
    const m = /^((?:\w+::)*[A-Z][A-Z0-9_]*)(?:\[(\d+)\])?/.exec(s);
    if (!m || !this.plainTail(s.slice(m[0].length))) return null;
    const v = this.constant(m[1], module, uses);
    return m[2] === undefined ? v : Array.isArray(v) ? (v[Number(m[2])] ?? null) : null;
  }

  /** Whether what follows a value only changes its Rust type: `.iter().map(…Val::Str…).collect()`. */
  plainTail(tail: string): boolean {
    const t = tail.replace(/\s+/g, "");
    return /^(?:\.(?:into|to_vec|iter|into_iter|copied)\(\)|\.map\(\|&?\w+\|Val::Str\(\(?\*?\w+\)?\.into\(\)\)\)|\.collect\(\))*$/.test(t);
  }

  constant(path: string, module: string, uses: Map<string, string>): Value {
    const parts = path.replace(/^(?:crate|super)::/, "").split("::");
    const first = uses.get(parts[0]);
    if (first) parts.splice(0, 1, ...first.split("::"));
    const name = parts.pop()!;
    const where = parts.length ? parts : [module];
    const src = this.sources(where.join("/"));
    const at = new RegExp(`const ${name}:[^=]*=`).exec(src);
    if (!at) return null;
    const from = at.index + at[0].length;
    const body = src.slice(from);
    let end = 0;
    for (let depth = 0; end < body.length; end++) {
      if ("([{".includes(body[end])) depth++;
      else if (")]}".includes(body[end])) depth--;
      else if (body[end] === ";" && depth === 0) break;
    }
    return this.value(body.slice(0, end).replace(/\/\/.*$/gm, ""), where.join("/"));
  }
}

/** A value as `config.toml` spells it. */
function toml(v: Value): string | null {
  if (v === null) return null;
  return Array.isArray(v) ? (v.length ? null : "[]") : JSON.stringify(v);
}

/** The names a match arm brings in with `use`. */
function usesOf(arm: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const [, mod, names, alias] of arm.matchAll(/use crate::(\w+)(?:::(?:\{([^}]*)\}|\w+)| as (\w+))?;/g)) {
    if (alias) out.set(alias, mod);
    for (const n of (names ?? "").split(",").map((x) => x.trim()).filter(Boolean)) out.set(n, `${mod}::${n}`);
  }
  return out;
}

const kebab = (s: string) => s.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
const bool = (key: string, on: Value, label: string): Setting => ({ key, kind: "bool", default: toml(on), options: [], label });

/** The settings five plugins build in a loop, read from the lists the loops go over. */
function looped(id: string, arm: string, sources: Sources): Setting[] | null {
  const src = sources(id);
  if (id === "custom_sounds") {
    const at = src.indexOf("const SOUNDS");
    const list = inside(src, src.indexOf("= &[", at) + 4);
    return args(list).map((t) => /"(\w+)"/.exec(t)![1]).map((key) => ({ key, kind: "text", default: '""', options: [], label: `setting-sound-${kebab(key)}` }));
  }
  if (id === "hide_nitro_clutter") {
    const labels = [...arm.matchAll(/"(setting-[\w-]+)"/g)].map((m) => m[1]);
    const at = src.indexOf("const SETTINGS");
    return [...src.slice(at, src.indexOf("];", at)).matchAll(/\("(\w+)", (true|false)\)/g)].map((m, i) => bool(m[1], m[2] === "true", labels[i]));
  }
  if (id === "formatting_bar") return [...src.matchAll(/\bbutton\(\w+, "(\w+)", "(setting-[\w-]+)"\)/g)].map((m) => bool(m[1], true, m[2]));
  if (id === "staff_tags") {
    const plain = [...arm.matchAll(/switch\("(\w+)", (true|false), "(setting-[\w-]+)"\)/g)].map((m) => bool(m[1], m[2] === "true", m[3]));
    const ranks = [...src.slice(src.indexOf("fn text_key")).matchAll(/Rank::\w+ => "(\w+)Text"/g)].map((m) => m[1]);
    return [...plain, ...ranks.flatMap((r): Setting[] => [bool(r, true, `setting-staff-${r}`), { key: `${r}Text`, kind: "text", default: '""', options: [], label: `setting-staff-${r}-text` }])];
  }
  return null;
}

/** Parses `specs()` of settings.rs: plugin id → its settings, in the settings tab's order. */
export function parseSettingsRs(rs: string, sources: Sources = () => ""): Map<string, Setting[]> {
  const out = new Map<string, Setting[]>();
  const start = rs.indexOf("pub fn specs(");
  if (start < 0) return out;
  const body = rs.slice(start).replace(/^\s*\/\/.*$/gm, "");
  const reader = new Reader(sources);
  const arms = [...body.matchAll(/^ {8}"([a-z0-9_]+)"\s*=>/gm)];
  arms.forEach((arm, i) => {
    const id = arm[1];
    const end = i + 1 < arms.length ? arms[i + 1].index! : body.length;
    const text = body.slice(arm.index! + arm[0].length, end);
    const uses = usesOf(text);
    const read = (x: string) => reader.value(x, "", uses);
    const own = looped(id, text, sources);
    if (own) {
      out.set(id, own);
      return;
    }
    const found: Setting[] = [];
    // `(KEY, true, "setting-…")` rows of an arm that maps them to switches.
    if (/^\s*\[/.test(text)) {
      for (const row of args(inside(text, text.indexOf("[") + 1))) {
        const [key, on, label] = args(row.trim().slice(1, -1)).map(read);
        if (typeof key === "string" && typeof label === "string") found.push(bool(key, on, label));
      }
    }
    for (const call of text.matchAll(/SettingSpec::(new|choice)\(|(?<!let )\bchoice\(/g)) {
      const at = call.index! + call[0].length;
      const inner = inside(text, at);
      const a = args(inner);
      const key = read(a[0]);
      const label = read(a[a.length - 1]);
      if (typeof key !== "string" || typeof label !== "string" || !label.startsWith("setting-")) continue;
      if (call[1] === "new") {
        const kind = /SettingKind::(\w+)/.exec(a[1])?.[1].toLowerCase() as SettingKind;
        const limits = /^\)\s*\.ranged\(/.exec(text.slice(at + inner.length));
        const range = limits ? args(inside(text, at + inner.length + limits[0].length)).map(read) : [];
        found.push({
          key, kind, default: toml(read(a[2])), options: [], label,
          ...(range.length === 2 && range.every((n) => typeof n === "number") ? { range: range as [number, number] } : {}),
        });
        continue;
      }
      // `choice(key, values, label)` is a short form in one arm: the first value is the default.
      const options = read(a[1]);
      const values = Array.isArray(options) ? options.map(toml) : [];
      const complete = values.every((o): o is string => o !== null) ? values : [];
      found.push({ key, kind: "choice", default: call[1] ? toml(read(a[2])) : (complete[0] ?? null), options: complete, label });
    }
    if (found.length) out.set(id, found);
  });
  return out;
}

/** The `key = value` messages of a Fluent file (indented lines continue the value). */
export function parseFtl(ftl: string): Map<string, string> {
  const out = new Map<string, string>();
  let last: string | null = null;
  for (const line of ftl.split(/\r?\n/)) {
    const m = /^([A-Za-z][\w-]*)\s*=\s*(.*)$/.exec(line);
    if (m) {
      last = m[1];
      out.set(last, m[2].trim());
    } else if (last && /^\s+\S/.test(line) && !/^\s*[.[*]/.test(line)) {
      out.set(last, `${out.get(last)} ${line.trim()}`.trim());
    } else {
      last = null;
    }
  }
  return out;
}

/** A plugin name and an id in one form: `ClearURLs` and `clear_urls` both give `clearurls`. */
export function idKey(nameOrId: string): string {
  return nameOrId.toLowerCase().replace(/[^a-z0-9]/g, "");
}

const CRATE = resolve(process.cwd(), "../crates/phoecord-plugins");
/** The source of a plugin's module, `voice_rejoin` or `volume_booster/exact`. */
export const pluginSource: Sources = (module) => {
  const file = [`${module}.rs`, `${module}/mod.rs`].map((f) => resolve(CRATE, "src", f)).find((f) => existsSync(f));
  return file ? readFileSync(file, "utf8") : "";
};
let cache: Map<string, Setting[]> | null = null;
const ftlCache = new Map<string, Map<string, string>>();

/** Every plugin id that has settings, with them. */
export function allSettings(): Map<string, Setting[]> {
  return (cache ??= parseSettingsRs(readFileSync(resolve(CRATE, "src/settings.rs"), "utf8"), pluginSource));
}

/** The settings of the plugin called `name` in docs/PLUGINS.md, or an empty list. */
export function settingsOf(name: string): { id: string; settings: Setting[] } | null {
  for (const [id, settings] of allSettings()) if (idKey(id) === idKey(name)) return { id, settings };
  return null;
}

/** A setting's label in `lang`, falling back to English and then to the key, as the setup does. */
export function labelOf(id: string, label: string, lang: Lang): string {
  return labelIn(id, label, lang) ?? label;
}

/**
 * A choice's values: from the code, or, where the code works the list out, from the names the app
 * gives them (`<label>-option-<value>`).
 */
export function optionsOf(id: string, setting: Setting): string[] {
  if (setting.options.length || setting.kind !== "choice") return setting.options;
  labelIn(id, setting.label, "en");
  const start = `${setting.label}-option-`;
  return [...(ftlCache.get(`en/${id}`)?.keys() ?? [])].filter((k) => k.startsWith(start)).map((k) => JSON.stringify(k.slice(start.length)));
}

/** The app's name for a choice's value (`setting-…-option-<value>`), or null when it has none. */
export function optionOf(id: string, label: string, value: string, lang: Lang): string | null {
  return labelIn(id, `${label}-option-${value.replace(/^"|"$/g, "")}`, lang);
}

function ftl(id: string, lang: string): Map<string, string> {
  const file = resolve(CRATE, "i18n", lang, `${id}.ftl`);
  const k = `${lang}/${id}`;
  if (!ftlCache.has(k)) ftlCache.set(k, existsSync(file) ? parseFtl(readFileSync(file, "utf8")) : new Map());
  return ftlCache.get(k)!;
}

function labelIn(id: string, label: string, lang: Lang): string | null {
  return ftl(id, lang).get(label) || ftl(id, "en").get(label) || null;
}

let modules: Map<string, string> | null = null;

/** The id of the plugin called `name` in docs/PLUGINS.md (`message_logger`), or null. */
export function idOf(name: string): string | null {
  modules ??= new Map(readdirSync(resolve(CRATE, "src")).map((f) => f.replace(/\.rs$/, "")).map((id) => [idKey(id), id]));
  // A few plugins are the loader's own and have no module here.
  const own: Record<string, string> = { AlwaysTrust: "always_trust", NoUnblockToJump: "no_unblock_to_jump", ShowAllMessageButtons: "show_all_message_buttons", ReadAllNotificationsButton: "read_all_notifications_button" };
  return modules.get(idKey(name)) ?? own[name] ?? null;
}

/** A plugin's own messages in `lang`. */
export function pluginFtl(name: string, lang: Lang): Map<string, string> | null {
  const id = idOf(name);
  return id ? ftl(id, lang) : null;
}
