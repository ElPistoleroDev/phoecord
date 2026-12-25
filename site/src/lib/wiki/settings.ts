import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "settings",
  group: "use",
  title: ["PhoeCord's pages in Discord", "Страницы PhoeCord в Discord", "Discord'daki PhoeCord sayfaları"],
  short: ["Pages in Discord", "Страницы в Discord", "Discord'daki sayfalar"],
  lead: [
    "On Discord Phoenix PhoeCord has its own section at the end of Discord's settings.",
    "В Discord Phoenix у PhoeCord свой раздел в конце настроек Discord.",
    "Discord Phoenix'te PhoeCord'un, Discord ayarlarının sonunda kendi bölümü vardır.",
  ],
  description: [
    "PhoeCord's section in Discord Phoenix's settings: its own options, the Plugins page with filters, Themes, Backup & Restore, and pages of plugins.",
    "Раздел PhoeCord в настройках Discord Phoenix: свои параметры, страница плагинов с фильтрами, темы, резервная копия и страницы плагинов.",
    "Discord Phoenix ayarlarındaki PhoeCord bölümü: kendi seçenekleri, filtreli Eklentiler sayfası, temalar, yedekleme ve eklentilerin sayfaları.",
  ],
  sections: [
    {
      id: "settings-pages",
      title: ["The section", "Раздел", "Bölüm"],
      blocks: [
        { p: [
          "Open Discord's settings and scroll the list on the left to its end. There are always four pages: **{phoenix-sidebar-phoecord}**, **{phoenix-sidebar-plugins}**, **{phoenix-sidebar-themes}** and **{phoenix-sidebar-backup}**. Some plugins add their own while they are on: **{phoenix-sidebar-experiments}** (Experiments), **{phoenix-sidebar-sessions}** (BetterSessions), **{phoenix-sidebar-implicit}** (ImplicitRelationships) and **{phoenix-sidebar-quests}**.",
          "Откройте настройки Discord и прокрутите список слева до конца. Четыре страницы есть всегда: **{phoenix-sidebar-phoecord}**, **{phoenix-sidebar-plugins}**, **{phoenix-sidebar-themes}** и **{phoenix-sidebar-backup}**. Некоторые плагины добавляют свою, пока включены: **{phoenix-sidebar-experiments}** (Experiments), **{phoenix-sidebar-sessions}** (BetterSessions), **{phoenix-sidebar-implicit}** (ImplicitRelationships) и **{phoenix-sidebar-quests}**.",
          "Discord ayarlarını aç ve soldaki listeyi sonuna kadar kaydır. Dört sayfa her zaman vardır: **{phoenix-sidebar-phoecord}**, **{phoenix-sidebar-plugins}**, **{phoenix-sidebar-themes}** ve **{phoenix-sidebar-backup}**. Bazı eklentiler açıkken kendi sayfasını ekler: **{phoenix-sidebar-experiments}** (Experiments), **{phoenix-sidebar-sessions}** (BetterSessions), **{phoenix-sidebar-implicit}** (ImplicitRelationships) ve **{phoenix-sidebar-quests}**.",
        ] },
      ],
    },
    {
      id: "page-phoecord",
      title: ["The page “{phoenix-sidebar-phoecord}”", "Страница «{phoenix-sidebar-phoecord}»", "\"{phoenix-sidebar-phoecord}\" sayfası"],
      blocks: [
        { p: [
          "Buttons: **{phoenix-pc-open-folder}**, **{phoenix-pc-restart}** and **{phoenix-pc-source}**. Under them:",
          "Кнопки: **{phoenix-pc-open-folder}**, **{phoenix-pc-restart}** и **{phoenix-pc-source}**. Ниже:",
          "Düğmeler: **{phoenix-pc-open-folder}**, **{phoenix-pc-restart}** ve **{phoenix-pc-source}**. Altında:",
        ] },
        { table: {
          head: [["Setting", "Настройка", "Ayar"], ["At first", "Сначала", "Başta"], ["What it does", "Что делает", "Ne yapar"]],
          rows: [
            ["{phoenix-pc-language}", "{phoenix-pc-language-system}", ["The language of PhoeCord's pages, menus and messages.", "Язык страниц, меню и сообщений PhoeCord.", "PhoeCord sayfalarının, menülerinin ve mesajlarının dili."]],
            ["{phoenix-pc-upstream}", ["empty", "пусто", "boş"], "{phoenix-pc-upstream-hint}"],
            ["{phoenix-pc-safe-mode}", "{phoenix-settings-on}", "{phoenix-pc-safe-mode-hint}"],
            ["{phoenix-pc-full-ready}", "{phoenix-settings-on}", "{phoenix-pc-full-ready-hint}"],
            ["{phoenix-pc-no-expiry}", "{phoenix-settings-off}", "{phoenix-pc-no-expiry-hint}"],
            ["{phoenix-pc-analytics}", "{phoenix-settings-on}", "{phoenix-pc-analytics-hint}"],
            ["{phoenix-pc-updates}", "{phoenix-settings-on}", "{phoenix-pc-updates-hint}"],
            ["{phoenix-pc-transport}", "{phoenix-pc-transport-auto}", "{phoenix-pc-transport-hint}"],
          ],
        } },
      ],
    },
    {
      id: "page-plugins",
      title: ["The page “{phoenix-sidebar-plugins}”", "Страница «{phoenix-sidebar-plugins}»", "\"{phoenix-sidebar-plugins}\" sayfası"],
      blocks: [
        { ul: [
          [
            "**The card** of each plugin has a switch, a star for your favourites and a cog (or an info icon when there is nothing to set). A plugin that is read at start shows a restart card when you switch it.",
            "**Карточка** каждого плагина: переключатель, звёздочка для избранного и шестерёнка (или значок «i», если настроек нет). Если плагин читается при запуске, после переключения появится карточка о перезапуске.",
            "Her eklentinin **kartında** bir anahtar, favori yıldızı ve dişli (ayarı yoksa bilgi simgesi) vardır. Başlangıçta okunan bir eklentiyi değiştirince yeniden başlatma kartı çıkar.",
          ],
          [
            "**Finding one:** the search, and filters: **{phoenix-plugins-filter-all}**, **{phoenix-plugins-filter-favorites}**, **{phoenix-plugins-filter-on}**, **{phoenix-plugins-filter-off}**, **{phoenix-plugins-filter-new}**, **{phoenix-plugins-filter-user}**, **{phoenix-plugins-filter-api}** and **{phoenix-plugins-filter-tags}**.",
            "**Найти нужный:** поиск и фильтры: **{phoenix-plugins-filter-all}**, **{phoenix-plugins-filter-favorites}**, **{phoenix-plugins-filter-on}**, **{phoenix-plugins-filter-off}**, **{phoenix-plugins-filter-new}**, **{phoenix-plugins-filter-user}**, **{phoenix-plugins-filter-api}** и **{phoenix-plugins-filter-tags}**.",
            "**Birini bulmak:** arama ve filtreler: **{phoenix-plugins-filter-all}**, **{phoenix-plugins-filter-favorites}**, **{phoenix-plugins-filter-on}**, **{phoenix-plugins-filter-off}**, **{phoenix-plugins-filter-new}**, **{phoenix-plugins-filter-user}**, **{phoenix-plugins-filter-api}** ve **{phoenix-plugins-filter-tags}**.",
          ],
          [
            "**{phoenix-plugins-all-off}** switches everything off and remembers what was on. **{phoenix-plugins-back-on}** brings the same ones back, also after a restart.",
            "**{phoenix-plugins-all-off}** выключает всё и запоминает, что было включено. **{phoenix-plugins-back-on}** возвращает те же, в том числе после перезапуска.",
            "**{phoenix-plugins-all-off}** her şeyi kapatır ve neyin açık olduğunu hatırlar. **{phoenix-plugins-back-on}** yeniden başlattıktan sonra bile aynılarını geri getirir.",
          ],
          [
            "**{phoenix-plugins-ui-elements}** has a switch for each button that plugins put over the chat box.",
            "**{phoenix-plugins-ui-elements}**: переключатель для каждой кнопки, которую плагины ставят над полем сообщения.",
            "**{phoenix-plugins-ui-elements}** bölümünde, eklentilerin mesaj kutusunun üstüne koyduğu her düğme için bir anahtar vardır.",
          ],
          [
            "**{phoenix-settings-install}** adds a plugin somebody else wrote.",
            "**{phoenix-settings-install}** добавляет плагин, который написал кто-то другой.",
            "**{phoenix-settings-install}** başkasının yazdığı bir eklentiyi ekler.",
          ],
        ] },
        { p: ["How plugins work: [Plugins](/wiki/plugins).", "Как устроены плагины: [Плагины](/wiki/plugins).", "Eklentiler nasıl çalışır: [Eklentiler](/wiki/plugins)."] },
      ],
    },
    {
      id: "page-themes",
      title: ["The page “{phoenix-sidebar-themes}”", "Страница «{phoenix-sidebar-themes}»", "\"{phoenix-sidebar-themes}\" sayfası"],
      blocks: [
        { p: [
          "A click on a theme applies it at once. The page also has **{phoenix-themes-schedule-title}**, **{phoenix-themes-backdrop-title}**, **{phoenix-themes-link-title}**, **{phoenix-quick-css-title}** and **{phoenix-icon-packs-title}**. Each is explained in [Themes](/wiki/themes).",
          "Щелчок по теме сразу её применяет. На странице есть и **{phoenix-themes-schedule-title}**, **{phoenix-themes-backdrop-title}**, **{phoenix-themes-link-title}**, **{phoenix-quick-css-title}** и **{phoenix-icon-packs-title}**. Всё это объяснено в разделе [Темы](/wiki/themes).",
          "Bir temaya tıklamak onu hemen uygular. Sayfada **{phoenix-themes-schedule-title}**, **{phoenix-themes-backdrop-title}**, **{phoenix-themes-link-title}**, **{phoenix-quick-css-title}** ve **{phoenix-icon-packs-title}** da vardır. Hepsi [Temalar](/wiki/themes) bölümünde anlatılıyor.",
        ] },
      ],
    },
    {
      id: "page-backup",
      title: ["The page “{phoenix-sidebar-backup}”", "Страница «{phoenix-sidebar-backup}»", "\"{phoenix-sidebar-backup}\" sayfası"],
      blocks: [
        { p: [
          "Saves your setup to one file and reads it back: [Backup](/wiki/updates#backup).",
          "Сохраняет ваши настройки в один файл и читает его обратно: [Резервная копия](/wiki/updates#backup).",
          "Kurulumunu tek dosyaya kaydeder ve geri okur: [Yedekleme](/wiki/updates#backup).",
        ] },
      ],
    },
  ],
};
