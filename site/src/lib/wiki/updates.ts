import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "updates",
  group: "use",
  title: ["Updates, backup and moving settings", "Обновления, резервная копия и перенос настроек", "Güncellemeler, yedekleme ve ayarları taşımak"],
  short: ["Updates and backup", "Обновления и копия", "Güncelleme ve yedek"],
  lead: [
    "How PhoeCord keeps itself new, how to save your setup, and how to bring plugins over from Vencord.",
    "Как PhoeCord обновляется, как сохранить свои настройки и как перенести плагины из Vencord.",
    "PhoeCord kendini nasıl güncel tutar, kurulumunu nasıl kaydedersin ve eklentileri Vencord'dan nasıl getirirsin.",
  ],
  description: [
    "PhoeCord's automatic updates and how they are checked, backup and restore, sharing a plugin list, and importing plugins and themes from Vencord.",
    "Автоматические обновления PhoeCord и их проверка, резервная копия и восстановление, список плагинов и перенос плагинов и тем из Vencord.",
    "PhoeCord'un otomatik güncellemeleri ve nasıl doğrulandıkları, yedekleme ve geri yükleme, eklenti listesi, Vencord'dan eklenti ve tema aktarma.",
  ],
  sections: [
    {
      id: "auto-updates",
      title: ["Automatic updates", "Автоматические обновления", "Otomatik güncellemeler"],
      blocks: [
        { p: [
          "At most once an hour an installed PhoeCord asks GitHub for a newer release. It downloads the installer in the background, checks it, and installs it when no Discord is open: when you start Discord with the shortcut, when the PhoeCord window opens, or after you close Discord. Never while you use Discord. A note in Discord says when an update is ready, and another one after it links to what is new.",
          "Не чаще раза в час установленный PhoeCord спрашивает GitHub о новом релизе. Установщик скачивается в фоне, проверяется и ставится, когда Discord закрыт: при запуске Discord ярлыком, при открытии окна PhoeCord или после закрытия Discord. Пока вы пользуетесь Discord, никогда. Уведомление в Discord говорит, что обновление готово, а второе, уже после него, даёт ссылку на список изменений.",
          "Kurulu PhoeCord en çok saatte bir GitHub'a yeni sürüm olup olmadığını sorar. Kurulum dosyasını arka planda indirir, denetler ve hiçbir Discord açık değilken kurar: Discord'u kısayolla başlattığında, PhoeCord penceresi açıldığında veya Discord'u kapattıktan sonra. Sen Discord'u kullanırken asla. Güncelleme hazır olunca Discord'da bir not çıkar, güncellemeden sonraki ikinci not yeniliklere bağlantı verir.",
        ] },
        { ul: [
          [
            "**What it accepts:** only a published release, newer than yours, whose list of files is signed with PhoeCord's key and whose installer matches that list. Anything else is refused and nothing is installed.",
            "**Что принимается:** только опубликованный релиз новее вашего, у которого список файлов подписан ключом PhoeCord, а установщик совпадает с этим списком. Всё остальное отклоняется, и ничего не ставится.",
            "**Neyi kabul eder:** yalnızca seninkinden yeni, yayımlanmış, dosya listesi PhoeCord'un anahtarıyla imzalı ve kurulum dosyası bu listeyle eşleşen bir sürüm. Gerisi reddedilir ve hiçbir şey kurulmaz.",
          ],
          [
            "**On Linux** the PhoeCord window asks for your password, so open the window to install.",
            "**На Linux** пароль спрашивает окно PhoeCord, поэтому для установки откройте его.",
            "**Linux'ta** parolanı PhoeCord penceresi sorar, kurmak için pencereyi aç.",
          ],
          [
            "**Switch it off:** **{gui-settings-update-switch}** in the window or on PhoeCord's page, or `[update] auto = false` in `config.toml`. `phoecord upgrade` still checks when you ask.",
            "**Выключить:** **{gui-settings-update-switch}** в окне или на странице PhoeCord либо `[update] auto = false` в `config.toml`. Команда `phoecord upgrade` проверит, когда вы попросите.",
            "**Kapatmak:** pencerede veya PhoeCord sayfasında **{gui-settings-update-switch}** ya da `config.toml` içinde `[update] auto = false`. `phoecord upgrade` istediğinde yine denetler.",
          ],
          [
            "**Not updated by itself:** the command-line archives and copies built from source.",
            "**Сами не обновляются:** архивы с консольной программой и сборки из исходников.",
            "**Kendiliğinden güncellenmeyenler:** komut satırı arşivleri ve kaynak koddan derlenen kopyalar.",
          ],
          [
            "**Discord's own builds** are another thing: [Which Phoenix starts](/wiki/launch#phoenix-builds).",
            "**Сборки самого Discord** это другое: [Какой Phoenix запускается](/wiki/launch#phoenix-builds).",
            "**Discord'un kendi sürümleri** ayrı bir konudur: [Hangi Phoenix başlar](/wiki/launch#phoenix-builds).",
          ],
        ] },
        { p: ["By hand, step by step: [Updating PhoeCord](/guides/update-phoecord).", "Вручную, по шагам: [Обновление PhoeCord](/guides/update-phoecord).", "Elle, adım adım: [PhoeCord'u güncellemek](/guides/update-phoecord)."] },
      ],
    },
    {
      id: "backup",
      title: "{phoenix-backup-title}",
      blocks: [
        { p: [
          "The **{phoenix-sidebar-backup}** page in Discord's settings writes one file, `phoecord-backup.toml`, and reads it back. Before anything changes you see what will.",
          "Страница **{phoenix-sidebar-backup}** в настройках Discord записывает один файл, `phoecord-backup.toml`, и читает его обратно. Прежде чем что-то поменяется, вы видите, что именно.",
          "Discord ayarlarındaki **{phoenix-sidebar-backup}** sayfası tek bir dosya, `phoecord-backup.toml` yazar ve geri okur. Bir şey değişmeden önce nelerin değişeceğini görürsün.",
        ] },
        { ul: [
          ["**In it:** which plugins are on and their settings, the active theme, PhoeCord's language, the upstream proxy and the loading of servers.", "**Внутри:** какие плагины включены и их настройки, действующая тема, язык PhoeCord, адрес прокси и загрузка серверов.", "**İçinde:** hangi eklentilerin açık olduğu ve ayarları, etkin tema, PhoeCord'un dili, üst proxy ve sunucuların yüklenmesi."],
          ["**Never in it:** tokens and API keys. Also not: your other themes, Quick CSS, icon packs and what plugins have stored, such as kept messages.", "**Чего там нет никогда:** токенов и ключей API. Нет и других ваших тем, быстрого CSS, наборов иконок и того, что накопили плагины, например сохранённых сообщений.", "**İçinde asla olmayanlar:** token'lar ve API anahtarları. Diğer temaların, hızlı CSS, simge paketleri ve eklentilerin sakladıkları (örneğin tutulan mesajlar) da yoktur."],
          ["**On import** a setting that the file does not mention goes back to its default; a plugin it does not mention stays as it is.", "**При импорте** настройка, о которой в файле ничего нет, возвращается к значению по умолчанию, а плагин, которого в файле нет, остаётся как был.", "**İçe aktarırken** dosyada geçmeyen bir ayar varsayılanına döner; dosyada geçmeyen bir eklenti olduğu gibi kalır."],
        ] },
        { p: ["To move everything to another computer: [Moving your settings](/guides/move-settings).", "Перенести всё на другой компьютер: [Перенос настроек](/guides/move-settings).", "Her şeyi başka bir bilgisayara taşımak: [Ayarlarını taşımak](/guides/move-settings)."] },
      ],
    },
    {
      id: "plugin-list",
      title: ["Only the plugins", "Только плагины", "Yalnızca eklentiler"],
      blocks: [
        { p: [
          "**{gui-plugins-export}** and **{gui-plugins-import}** on the window's **{gui-tab-plugins}** tab save which plugins are on and their settings to `phoecord-plugins.toml`, handy to give to a friend. The same in a terminal: `phoecord plugins export` and `phoecord plugins import`. Before it is applied you see the changes.",
          "**{gui-plugins-export}** и **{gui-plugins-import}** на вкладке **{gui-tab-plugins}** в окне сохраняют в `phoecord-plugins.toml`, какие плагины включены и как настроены; удобно передать другу. То же в терминале: `phoecord plugins export` и `phoecord plugins import`. Перед применением показаны изменения.",
          "Penceredeki **{gui-tab-plugins}** sekmesinde **{gui-plugins-export}** ve **{gui-plugins-import}**, hangi eklentilerin açık olduğunu ve ayarlarını `phoecord-plugins.toml` dosyasına kaydeder; bir arkadaşına vermek için kullanışlıdır. Terminalde aynısı: `phoecord plugins export` ve `phoecord plugins import`. Uygulanmadan önce değişiklikleri görürsün.",
        ] },
      ],
    },
    {
      id: "vencord-migration",
      title: ["Coming from Vencord", "Переход с Vencord", "Vencord'dan geçiş"],
      blocks: [
        { ul: [
          [
            "**Plugins:** **{gui-plugins-vencord}** in the window, or `phoecord import-vencord`, reads the `settings.json` of Vencord, Vesktop or Equicord and switches on the PhoeCord plugins that match, with the settings of the same name and kind. It says how many it switched on and which have no match.",
            "**Плагины:** **{gui-plugins-vencord}** в окне или `phoecord import-vencord` читает `settings.json` от Vencord, Vesktop или Equicord и включает подходящие плагины PhoeCord с настройками того же имени и вида. Потом сообщает, сколько включено и у каких пары нет.",
            "**Eklentiler:** penceredeki **{gui-plugins-vencord}** veya `phoecord import-vencord`; Vencord, Vesktop ya da Equicord'un `settings.json` dosyasını okur ve eşleşen PhoeCord eklentilerini aynı ad ve türdeki ayarlarla açar. Kaç tanesini açtığını ve hangilerinin karşılığı olmadığını söyler.",
          ],
          [
            "**Themes:** a CSS theme keeps its colours, nothing else: [A theme from a link](/wiki/themes#from-link).",
            "**Темы:** от темы CSS остаются цвета и больше ничего: [Тема по ссылке](/wiki/themes#from-link).",
            "**Temalar:** bir CSS temasından yalnızca renkleri kalır: [Bağlantıdan tema](/wiki/themes#from-link).",
          ],
          [
            "**What has no match:** plugins that work on the web page itself, such as DevTools helpers and CSS fixes. The [Plugins](/plugins) page lists them as not applicable.",
            "**Чему нет пары:** плагинам, которые работают с самой веб-страницей, вроде помощников для DevTools и исправлений CSS. На странице [Плагины](/plugins) они отмечены как неприменимые.",
            "**Karşılığı olmayanlar:** web sayfasının kendisiyle çalışan eklentiler, örneğin DevTools yardımcıları ve CSS düzeltmeleri. [Eklentiler](/plugins) sayfasında uygulanamaz olarak durur.",
          ],
        ] },
        { p: [
          "Step by step: [Vencord on Discord Phoenix](/guides/vencord-for-discord-phoenix) and [BetterDiscord on Discord Phoenix](/guides/betterdiscord-on-discord-phoenix).",
          "По шагам: [Vencord в Discord Phoenix](/guides/vencord-for-discord-phoenix) и [BetterDiscord в Discord Phoenix](/guides/betterdiscord-on-discord-phoenix).",
          "Adım adım: [Discord Phoenix'te Vencord](/guides/vencord-for-discord-phoenix) ve [Discord Phoenix'te BetterDiscord](/guides/betterdiscord-on-discord-phoenix).",
        ] },
      ],
    },
  ],
};
