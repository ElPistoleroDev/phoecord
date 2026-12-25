/** What a group of plugins is about, in the order the wiki lists them. */
export type GroupId =
  | "messages" | "writing" | "media" | "emoji" | "voice" | "people"
  | "servers" | "notifications" | "look" | "activity" | "privacy" | "tools";

/**
 * How a plugin is used, and what it does not do, in English, Russian and Turkish. The rest of a
 * plugin's page (what it does, settings, defaults, restart, release) is read from the code.
 *
 * `on`: Windows, Linux and macOS in that order. `Y` works, `P` in part, `N` not there, `S` where
 * PhoeCord finds what it needs in that Discord build. Left out: `YYY` for a plugin that works on
 * Discord's traffic alone, `YYS` for one that draws on screen. Facts: docs/PLUGINS.md.
 *
 * In the texts `{:key}` is a message of the plugin's own `.ftl`, `{key}` one of the app's.
 */
export interface Help { group: GroupId; on?: string; en: string; ru: string; tr: string }
