import { LOOPED, SLASH } from "../plugin-help/slash-words.ts";
import { loadPlugins } from "../plugins.ts";
import { slashCommands } from "../slash.ts";
import { page as address } from "../links.ts";
import { idKey } from "../settings.ts";
import { appText } from "../ui.ts";
import { t, type Lang } from "../../i18n.ts";
import type { Block } from "../richtext.ts";
import type { T, TPage, TSection } from "./types.ts";

/** The terminal commands by topic: how each is typed, and the app's own text about it. */
export const CLI: { id: string; title: T; rows: [use: string, key: string][] }[] = [
  { id: "cli-setup", title: ["Set up and start", "Установка и запуск", "Kurma ve başlatma"], rows: [
    ["setup", "cmd-setup"], ["launch", "cmd-launch"], ["run", "cmd-run"], ["stop", "cmd-stop"], ["uninstall", "cmd-uninstall"],
    ["upgrade", "cmd-upgrade"], ["autostart discord on|off", "cmd-autostart-discord"], ["safe-mode on|off", "cmd-safe-mode"],
    ["trust", "cmd-trust"], ["untrust", "cmd-untrust"], ["paths", "cmd-paths"], ["selftest", "cmd-selftest"], ["phoenix install", "cmd-phoenix-install"],
  ] },
  { id: "cli-plugins", title: ["Plugins", "Плагины", "Eklentiler"], rows: [
    ["plugins", "cmd-plugins"], ["enable <id>", "cmd-enable"], ["disable <id>", "cmd-disable"], ["toggle <id>", "cmd-toggle"],
    ["plugins export <file>", "cmd-plugins-export"], ["plugins import <file>", "cmd-plugins-import"], ["import-vencord", "cmd-import-vencord"],
    ["catalog", "cmd-catalog"], ["install <id|url|file>", "cmd-install"], ["update [id]", "cmd-update"], ["remove <id>", "cmd-remove"], ["log", "cmd-log"],
  ] },
  { id: "cli-themes", title: ["Themes", "Темы", "Temalar"], rows: [
    ["theme install <url>", "cmd-theme-install"], ["theme import <css>", "cmd-theme-import"], ["theme quick-css on|off|path", "cmd-theme-quick-css"],
    ["theme icons list", "cmd-theme-icons-list"], ["theme icons install <from>", "cmd-theme-icons-install"], ["theme icons use <id>", "cmd-theme-icons-use"],
    ["theme icons remove <id>", "cmd-theme-icons-remove"], ["theme elements on|off|dump|reset|tree", "cmd-theme-elements"],
  ] },
  { id: "cli-dev", title: ["For developers", "Для разработчиков", "Geliştiriciler için"], rows: [
    ["dev console", "cmd-dev-console"], ["dev watch <folder>", "cmd-dev-watch"], ["dev record-fixtures", "cmd-dev-record-fixtures"], ["dev inspect-pe <exe>", "cmd-dev-inspect-pe"],
    ["sigs <exe>", "cmd-sigs"], ["check <exe>", "cmd-check"], ["signatures install <file>", "cmd-signatures-install"], ["signatures list", "cmd-signatures-list"],
  ] },
];

/** The options worth knowing, with the command they belong to. */
export const OPTIONS: [use: string, key: string][] = [
  ["--lang <language>", "cli-arg-lang"],
  ["launch --channel <discord>", "cli-arg-channel"], ["launch --release <stable|canary>", "cli-arg-release"], ["launch --build <build>", "cli-arg-build"],
  ["launch --safe", "cli-arg-safe"], ["launch --gate-only", "cli-arg-gate-only"], ["launch --full", "cli-arg-full"], ["launch --transport <way>", "cli-arg-transport"],
  ["setup --channel <discord>", "cli-arg-setup-channel"], ["setup --accept-terms", "cli-arg-accept-terms"], ["setup --no-discord-autostart", "cli-arg-setup-no-discord-autostart"], ["setup --loader", "cli-arg-setup-loader"],
  ["autostart discord on --channel <discord>", "cli-arg-autostart-discord-channel"], ["phoenix install --release <release>", "cli-arg-phoenix-install-release"], ["phoenix install --accept-terms", "cli-arg-phoenix-install-accept_terms"],
  ["import-vencord --path <file>", "cli-arg-import-path"], ["log -n <number>", "cli-arg-log-n"], ["install --yes", "cli-arg-yes"],
  ["theme install --yes", "cli-arg-theme-install-yes"], ["theme install --apply", "cli-arg-theme-install-apply"],
  ["theme import --out <file>", "cli-arg-theme-import-out"], ["theme import --name <name>", "cli-arg-theme-import-name"],
  ["theme elements dump --out <file>", "cli-arg-theme-elements-out"], ["theme elements tree --under <id>", "cli-arg-theme-elements-under"],
  ["dev console --filter <text>", "cli-arg-dev-console-filter"], ["dev console --plugin <id>", "cli-arg-dev-console-plugin"], ["dev watch --once", "cli-arg-dev-watch-once"],
];

/** Texts of the app that explain nothing to a user: the parents of commands and what PhoeCord runs itself. */
export const NOT_SHOWN = ["cmd-about", "cmd-dev", "cmd-signatures", "cmd-theme", "cmd-theme-icons", "cmd-phoenix", "cmd-phoenix-update", "cmd-resume-launch", "cmd-warm-client", "cmd-autostart",
  // What a command is given: `<file>`, `<id>` and the like stand in its own row.
  "cli-arg-install-target", "cli-arg-update-id", "cli-arg-remove-id", "cli-arg-check-exe", "cli-arg-signatures-install-source", "cli-arg-theme-import-css",
  "cli-arg-theme-install-url", "cli-arg-theme-icons-install-from", "cli-arg-theme-icons-use-id", "cli-arg-theme-icons-remove-id", "cli-arg-theme-elements-action", "cli-arg-autostart-discord-state",
  // For PhoeCord's own developers.
  "cli-arg-check-signatures", "cli-arg-check-no-addresses", "cli-arg-dev-watch-source", "cli-arg-dev-watch-plugins_dir", "cli-arg-dev-inspect-pe-file", "cli-arg-dev-inspect-pe-functions",
  "cli-arg-dev-record-fixtures-out", "cli-arg-dev-record-fixtures-channel", "cli-arg-dev-record-fixtures-command",
];

const HEAD: Record<Lang, [string, string]> = { en: ["Command", "What it does"], ru: ["Команда", "Что делает"], tr: ["Komut", "Ne yapar"] };
const table = (rows: [string, string][]) => (lang: Lang): Block => ({
  table: { head: HEAD[lang], rows: rows.map(([use, key]) => [`\`${use.startsWith("--") ? use : `phoecord ${use}`}\``, appText(lang, key)]) },
});

/** `/phoecord` commands with their plugin and options. */
function slash(lang: Lang): Block {
  const w = { en: ["Command", "What it does", "Plugin"], ru: ["Команда", "Что делает", "Плагин"], tr: ["Komut", "Ne yapar", "Eklenti"] }[lang];
  // The command's module is not always its plugin's name.
  const module: Record<string, string> = { exact: "volume_booster", read_all_notifications: "read_all_notifications_button" };
  const byId = new Map(loadPlugins().map((p) => [idKey(p.name), p]));
  const all = [...slashCommands(), ...Object.entries(LOOPED).map(([name, m]) => ({ name, module: m, options: [{ name: "message", required: false }] }))];
  return { table: { head: w, rows: all.sort((a, b) => a.name.localeCompare(b.name)).map((c) => {
    const p = byId.get(idKey(module[c.module] ?? c.module));
    const use = [`/phoecord ${c.name}`, ...c.options.map((o) => (o.required ? o.name : `[${o.name}]`))].join(" ");
    return [`\`${use}\``, SLASH[c.name][lang], p ? `[${p.name}](${address(`${t(lang).prefix}/plugins/${p.slug}`)})` : "PhoeCord"];
  }) } };
}

export const PAGE: TPage = {
  slug: "commands",
  group: "reference",
  title: ["Commands", "Команды", "Komutlar"],
  lead: [
    "Every command: the ones you type in Discord's chat, and the ones for a terminal.",
    "Все команды: те, что набирают в чате Discord, и те, что для терминала.",
    "Bütün komutlar: Discord sohbetinde yazdıkların ve terminal için olanlar.",
  ],
  description: [
    "Every /phoecord command in Discord's chat and every phoecord command for the terminal, with options: setup, launch, plugins, themes and tools.",
    "Все команды /phoecord в чате Discord и все команды phoecord для терминала с параметрами: установка, запуск, плагины, темы и инструменты.",
    "Discord sohbetindeki bütün /phoecord komutları ve terminaldeki bütün phoecord komutları, seçenekleriyle: kurma, başlatma, eklentiler, temalar.",
  ],
  sections: [
    {
      id: "slash",
      title: ["Commands in chat", "Команды в чате", "Sohbetteki komutlar"],
      blocks: [
        { p: [
          "Type `/phoecord` in any chat and pick a command. A command works while its plugin is on. What is in square brackets can be left out. The answer is shown only to you, unless the command is there to send something.",
          "Наберите `/phoecord` в любом чате и выберите команду. Команда работает, пока включён её плагин. Что стоит в квадратных скобках, можно не писать. Ответ видите только вы, если только команда не для того, чтобы что-то отправить.",
          "Herhangi bir sohbette `/phoecord` yaz ve bir komut seç. Komut, eklentisi açıkken çalışır. Köşeli parantez içindekiler yazılmayabilir. Komutun işi bir şey göndermek değilse yanıtı yalnızca sen görürsün.",
        ] },
        slash,
      ],
    },
    {
      id: "commands",
      title: ["Commands in a terminal", "Команды в терминале", "Terminaldeki komutlar"],
      blocks: [
        { p: [
          "Everything the window does can also be done with the `phoecord` program. `phoecord --help` prints the list in your language, and `--help` after a command explains that one. On Windows use a normal terminal, not one inside another app from the Store.",
          "Всё, что делает окно, можно сделать и программой `phoecord`. `phoecord --help` выводит список на вашем языке, а `--help` после команды объясняет её. На Windows открывайте обычный терминал, а не тот, что встроен в приложение из Store.",
          "Pencerenin yaptığı her şey `phoecord` programıyla da yapılabilir. `phoecord --help` listeyi dilinde yazar, bir komuttan sonraki `--help` onu açıklar. Windows'ta Store'dan gelen başka bir uygulamanın içindekini değil, normal bir terminali kullan.",
        ] },
      ],
    },
    ...CLI.map((c): TSection => ({ id: c.id, title: c.title, blocks: [table(c.rows)] })),
    { id: "options", title: ["Options", "Параметры", "Seçenekler"], blocks: [table(OPTIONS)] },
  ],
};
