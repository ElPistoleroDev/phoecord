import { page as address } from "../links.ts";
import { GROUPS, HELP, systemsOf, type Works } from "../plugin-help/index.ts";
import { loadPlugins, type Plugin } from "../plugins.ts";
import { idOf } from "../settings.ts";
import { restartOf } from "../restart.ts";
import { pluginText } from "../ui.ts";
import { LANGS, t, type Lang } from "../../i18n.ts";
import type { TPage, TSection } from "./types.ts";

const built = loadPlugins().filter((p) => p.status === "done" || p.status === "partial");

const HEAD = {
  en: ["Plugin", "What it does", "Phoenix on", "Ordinary Discord", "Restart"],
  ru: ["Плагин", "Что делает", "Phoenix на", "Обычный Discord", "Перезапуск"],
  tr: ["Eklenti", "Ne yapar", "Phoenix", "Normal Discord", "Yeniden başlatma"],
};
const WORDS = {
  en: { all: "every system", part: "in part", some: "depends on the build", yes: "yes", no: "no", none: "no", since: "since" },
  ru: { all: "любой системе", part: "частично", some: "зависит от сборки", yes: "да", no: "нет", none: "нет", since: "с" },
  tr: { all: "her sistem", part: "kısmen", some: "derlemeye bağlı", yes: "evet", no: "hayır", none: "gerekmez", since: "sürüm" },
};
/** The coming release: its plugins are marked. */
const COMING = "1.6.0";

/** `every system`, or `Windows, Linux (in part)`. */
function where(p: Plugin, lang: Lang): string {
  const w = WORDS[lang];
  const s = systemsOf(p);
  const on = (["windows", "linux", "macos"] as const).filter((k) => s[k] !== "no");
  if (on.length === 3 && on.every((k) => s[k] === "yes")) return w.all;
  const name = { windows: "Windows", linux: "Linux", macos: "macOS" };
  const extra: Partial<Record<Works, string>> = { part: w.part, some: w.some };
  return on.map((k) => (extra[s[k]] ? `${name[k]} (${extra[s[k]]})` : name[k])).join(", ");
}

function row(p: Plugin, lang: Lang): string[] {
  const w = WORDS[lang];
  const electron = systemsOf(p).electron;
  const restart = HELP[p.name].en.includes("restart Discord.") || restartOf(idOf(p.name) ?? "") !== "live";
  const since = p.since === COMING ? ` (${w.since} ${COMING})` : "";
  return [
    `[${p.name}](${address(`${t(lang).prefix}/plugins/${p.slug}`)})${since}`,
    ((lang !== "en" && pluginText(lang, p.name)) || p.description).replace(/\[([^\]]+)\]\([^)]*\)/g, "$1"),
    where(p, lang), electron === "yes" ? w.yes : electron === "part" ? w.part : w.no, restart ? w.yes : w.none,
  ];
}

const lists: TSection[] = GROUPS.map((g) => ({
  id: `plugins-${g.id}`,
  title: [g.en, g.ru, g.tr],
  blocks: [(lang) => ({ table: { head: HEAD[lang], rows: built.filter((p) => HELP[p.name].group === g.id).sort((a, b) => a.name.localeCompare(b.name)).map((p) => row(p, lang)) } })],
}));

/** Every plugin in the wiki's list, for the test. */
export const LISTED = LANGS.map((l) => built.map((p) => row(p, l)));

export const PAGE: TPage = {
  slug: "plugins",
  group: "use",
  title: ["Plugins", "Плагины", "Eklentiler"],
  lead: [
    "How plugins are switched on and set up, and all {#built} of them by topic. A plugin's own page has its settings, commands and limits.",
    "Как включать и настраивать плагины, и все {#built} по темам. На странице плагина его настройки, команды и ограничения.",
    "Eklentiler nasıl açılır ve ayarlanır, ve konularına göre {#built} eklentinin hepsi. Eklentinin kendi sayfasında ayarları, komutları ve sınırları vardır.",
  ],
  description: [
    "How to use PhoeCord's plugins on Discord Phoenix and the ordinary Discord, and every plugin by topic: what it does, on which systems, and if it needs a restart.",
    "Как пользоваться плагинами PhoeCord в Discord Phoenix и обычном Discord и все плагины по темам: что делают, на каких системах и нужен ли перезапуск.",
    "PhoeCord eklentileri Discord Phoenix'te ve normal Discord'da nasıl kullanılır; konularına göre her eklenti: ne yapar, hangi sistemde, yeniden başlatma ister mi.",
  ],
  sections: [
    {
      id: "plugins-use",
      title: ["Using plugins", "Как пользоваться плагинами", "Eklentileri kullanmak"],
      blocks: [
        { ul: [
          [
            "**On and off:** on the **{phoenix-sidebar-plugins}** page in Discord's settings, on the window's **{gui-tab-plugins}** tab, with `phoecord enable` and `phoecord disable`, or with `/phoecord toggle` in chat. Only NoTrack and GlobalBadges are on from the start.",
            "**Включить и выключить:** на странице **{phoenix-sidebar-plugins}** в настройках Discord, на вкладке **{gui-tab-plugins}** в окне, командами `phoecord enable` и `phoecord disable` или `/phoecord toggle` в чате. Сразу включены только NoTrack и GlobalBadges.",
            "**Açmak ve kapatmak:** Discord ayarlarındaki **{phoenix-sidebar-plugins}** sayfasında, penceredeki **{gui-tab-plugins}** sekmesinde, `phoecord enable` ve `phoecord disable` komutlarıyla veya sohbette `/phoecord toggle` ile. Baştan yalnızca NoTrack ve GlobalBadges açıktır.",
          ],
          [
            "**Names and ids:** names are Vencord's where Vencord has the plugin. In commands and in `config.toml` the id is used, the same name in small letters with underscores: MessageLogger is `message_logger`.",
            "**Имена и id:** если плагин есть в Vencord, имя то же. В командах и в `config.toml` используется id, то же имя маленькими буквами с подчёркиваниями: MessageLogger это `message_logger`.",
            "**Adlar ve id'ler:** eklenti Vencord'da varsa adı aynıdır. Komutlarda ve `config.toml` dosyasında id kullanılır, yani aynı ad küçük harflerle ve alt çizgiyle: MessageLogger `message_logger` olur.",
          ],
          [
            "**When it starts:** most plugins and their settings work at once. One that is read at start needs a restart of Discord (Ctrl+R on Windows), the list below and the plugin's card say so. In the ordinary Discord a plugin that works on live events starts when Discord connects again, so restart it once.",
            "**Когда начинает работать:** большинство плагинов и настроек действуют сразу. Тем, что читаются при запуске, нужен перезапуск Discord (Ctrl+R на Windows), об этом говорят список ниже и карточка плагина. В обычном Discord плагин, который работает с живыми событиями, включается при новом подключении, поэтому один раз перезапустите Discord.",
            "**Ne zaman başlar:** çoğu eklenti ve ayarları hemen çalışır. Başlangıçta okunanlar Discord'un yeniden başlatılmasını ister (Windows'ta Ctrl+R); aşağıdaki liste ve eklentinin kartı bunu söyler. Normal Discord'da canlı olaylarla çalışan bir eklenti Discord yeniden bağlanınca başlar, bu yüzden bir kez yeniden başlat.",
          ],
          [
            "**Settings:** the cog on the plugin's card, or `[plugins.<id>]` in `config.toml`. The file is read again when you save it.",
            "**Настройки:** шестерёнка на карточке плагина или раздел `[plugins.<id>]` в `config.toml`. Файл перечитывается, когда вы его сохраняете.",
            "**Ayarlar:** eklentinin kartındaki dişli veya `config.toml` içinde `[plugins.<id>]`. Dosyayı kaydedince yeniden okunur.",
          ],
          [
            "**Menus and buttons:** entries in right-click menus show only where they fit, for example image entries on messages with an image. Icons over the chat box, under Home and in the title bar say their name when you point at them.",
            "**Меню и кнопки:** пункты в меню правого клика видны только там, где подходят, например пункты для картинок у сообщений с картинкой. Значки над полем сообщения, под «Домой» и в строке заголовка называют себя при наведении.",
            "**Menüler ve düğmeler:** sağ tık menüsündeki satırlar yalnızca uygun oldukları yerde çıkar, örneğin resim satırları resimli mesajlarda. Mesaj kutusunun üstündeki, Ana Sayfa'nın altındaki ve başlık çubuğundaki simgeler üzerlerine gelince adlarını söyler.",
          ],
          [
            "**Commands in chat:** type `/phoecord` and pick one. The answer is a message only you see. All of them: [Commands in chat](/wiki/commands#slash).",
            "**Команды в чате:** наберите `/phoecord` и выберите нужную. Ответ видите только вы. Весь список: [Команды в чате](/wiki/commands#slash).",
            "**Sohbetteki komutlar:** `/phoecord` yaz ve birini seç. Yanıtı yalnızca sen görürsün. Hepsi: [Sohbetteki komutlar](/wiki/commands#slash).",
          ],
          [
            "**Several accounts:** plugins work for all accounts you are signed in to.",
            "**Несколько аккаунтов:** плагины работают для всех аккаунтов, в которые вы вошли.",
            "**Birden çok hesap:** eklentiler giriş yaptığın bütün hesaplar için çalışır.",
          ],
        ] },
      ],
    },
    {
      id: "states",
      title: ["What the words in the catalogue mean", "Что значат слова в каталоге", "Katalogdaki sözcükler ne demek"],
      blocks: [
        { p: [
          "On the [Plugins](/plugins) page, which also lists Vencord plugins that PhoeCord does not have:",
          "На странице [Плагины](/plugins), где есть и те плагины Vencord, которых в PhoeCord нет:",
          "PhoeCord'da olmayan Vencord eklentilerini de listeleyen [Eklentiler](/plugins) sayfasında:",
        ] },
        { table: {
          head: [[
            "Status",
            "Статус",
            "Durum",
          ], [
            "Meaning",
            "Значение",
            "Anlamı",
          ]],
          rows: [
            [[
              "Ready",
              "Готов",
              "Hazır",
            ], [
              "Works today",
              "Работает уже сегодня",
              "Bugün çalışıyor",
            ]],
            [[
              "Partial",
              "Частично",
              "Kısmen",
            ], [
              "Works in part; the page says what is missing",
              "Работает не целиком; на странице сказано, чего не хватает",
              "Bir kısmı çalışıyor; eksikler sayfasında yazıyor",
            ]],
            [[
              "Planned",
              "В планах",
              "Planlandı",
            ], [
              "Not built yet",
              "Ещё не сделан",
              "Henüz yapılmadı",
            ]],
            [[
              "Built in",
              "Встроено",
              "Yerleşik",
            ], [
              "PhoeCord replaces it with its own feature (for example crash recovery)",
              "PhoeCord заменяет его своей функцией (например, восстановление после сбоя)",
              "PhoeCord bunun yerine kendi özelliğini kullanıyor (örneğin çökmeden sonra toparlanma)",
            ]],
            [[
              "Not applicable",
              "Неприменимо",
              "Uygulanamaz",
            ], [
              "Does not exist on a native client (DevTools, CSS fixes, web-only features)",
              "В нативном клиенте не существует (DevTools, правки CSS, веб-функции)",
              "Yerel bir istemcide karşılığı yok (DevTools, CSS düzeltmeleri, yalnızca web'de olan özellikler)",
            ]],
          ],
        } },
      ],
    },
    {
      id: "third-party",
      title: ["Plugins other people wrote", "Плагины других людей", "Başkalarının yazdığı eklentiler"],
      blocks: [
        { p: [
          "Install one from the catalog (**{gui-plugins-browse}** in the window, `phoecord catalog`), from a file or from an `https` link. Such a plugin runs closed off from your computer: it has no files and no network of its own, sees only the events it asked for and never your token. Before you install it, PhoeCord shows what it reads, what it may do and which sites it may reach. It loads without a restart, and a plugin from the catalog is updated with `phoecord update` or in the window.",
          "Поставить можно из каталога (**{gui-plugins-browse}** в окне, `phoecord catalog`), из файла или по ссылке `https`. Такой плагин отгорожен от компьютера: у него нет своих файлов и сети, он видит только те события, которые запросил, и никогда не видит токен. Перед установкой PhoeCord показывает, что он читает, что может и к каким сайтам обращается. Загружается он без перезапуска, а плагин из каталога обновляется командой `phoecord update` или в окне.",
          "Katalogdan (penceredeki **{gui-plugins-browse}**, `phoecord catalog`), bir dosyadan veya `https` bağlantısından kurabilirsin. Böyle bir eklenti bilgisayarından ayrılmış olarak çalışır: kendi dosyası ve ağı yoktur, yalnızca istediği olayları görür, token'ını asla görmez. Kurmadan önce PhoeCord neyi okuduğunu, neler yapabildiğini ve hangi sitelere ulaşabildiğini gösterir. Yeniden başlatmadan yüklenir; katalogdan gelen bir eklenti `phoecord update` ile veya pencerede güncellenir.",
        ] },
        { p: [
          "Want to write one? [Writing a plugin](/wiki/plugin-dev).",
          "Хотите написать свой? [Как написать плагин](/wiki/plugin-dev).",
          "Kendin mi yazmak istiyorsun? [Eklenti yazmak](/wiki/plugin-dev).",
        ] },
      ],
    },
    ...lists,
  ],
};
