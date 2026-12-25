import assert from "node:assert/strict";
import { test } from "node:test";
import { LANGS } from "../i18n.ts";
import { GROUPS, HELP, SETTING_SINCE, helpText } from "./plugin-help/index.ts";
import { LOOPED, SLASH } from "./plugin-help/slash-words.ts";
import { loadPlugins } from "./plugins.ts";
import { settingsOf } from "./settings.ts";
import { slashCommands } from "./slash.ts";

const built = loadPlugins().filter((p) => p.status === "done" || p.status === "partial");

test("every plugin that is built has an entry, and only such a one", () => {
  assert.deepEqual(built.filter((p) => !HELP[p.name]).map((p) => p.name), []);
  assert.deepEqual(Object.keys(HELP).filter((n) => !built.some((p) => p.name === n)), []);
  for (const [name, h] of Object.entries(HELP)) {
    assert.ok(GROUPS.some((g) => g.id === h.group), name);
    if (h.on) assert.match(h.on, /^[YPNS]{3}$/, name);
  }
});

test("an entry says the same in every language, with the app's own words in it", () => {
  for (const [name, h] of Object.entries(HELP)) {
    const keys = (s: string) => (s.match(/\{:?[a-z_][\w-]*\}/g) ?? []).sort().join();
    const code = (s: string) => [...new Set(s.match(/`[^`]+`/g) ?? [])].filter((c) => !/[А-Яа-я:<\[@]/.test(c) && !c.includes("ad")).sort().join();
    for (const l of LANGS) {
      const text = helpText(name, l)!;
      assert.ok(text.length > 30, `${name} ${l}`);
      assert.doesNotMatch(text, /[—–{}]/, `${name} ${l}`);
      assert.equal(keys(h[l]), keys(h.en), `${name} ${l}: other buttons`);
      if (!/[<:\[@]/.test(h.en.replace(/\{:/g, "{"))) assert.equal(code(h[l]), code(h.en), `${name} ${l}: other code`);
    }
  }
});

test("the texts name only settings and commands that exist", () => {
  const commands = new Set([...slashCommands().map((c) => c.name), ...Object.keys(LOOPED)]);
  assert.deepEqual(Object.keys(SLASH).sort(), [...commands].sort());
  for (const [name, h] of Object.entries(HELP)) {
    for (const [, c] of h.en.matchAll(/\/phoecord ([\w-]+)/g)) assert.ok(commands.has(c), `${name}: /phoecord ${c}`);
  }
  for (const id of Object.keys(SETTING_SINCE)) {
    const [name, key] = id.split(".");
    assert.ok(settingsOf(name)?.settings.some((s) => s.key === key), id);
  }
});
