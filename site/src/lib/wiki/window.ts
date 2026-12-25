import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "window",
  group: "use",
  title: ["The PhoeCord window", "Окно PhoeCord", "PhoeCord penceresi"],
  lead: [
    "The window you installed PhoeCord with stays as its control panel. What each tab does.",
    "Окно, через которое вы ставили PhoeCord, остаётся его пультом. Что делает каждая вкладка.",
    "PhoeCord'u kurduğun pencere onun denetim masası olarak kalır. Her sekme ne yapar.",
  ],
  description: [
    "Every tab of the PhoeCord window: installing and repairing, Discord builds, plugins and the catalog, the theme editor, settings, logs and the bypass.",
    "Все вкладки окна PhoeCord: установка и починка, сборки Discord, плагины и каталог, редактор тем, настройки, логи и обход блокировок.",
    "PhoeCord penceresinin bütün sekmeleri: kurma ve onarma, Discord sürümleri, eklentiler ve katalog, tema düzenleyici, ayarlar, günlükler, engel aşma.",
  ],
  sections: [
    {
      id: "tab-install",
      title: "{gui-tab-install}",
      blocks: [
        { ul: [
          [
            "**Your Discords.** A tile for each one found, with its state: PhoeCord on, not installed, needs repair, or starts without plugins. Pick one, then **{gui-install-action}** or open it. Installed somewhere else? **{gui-choose-folder}**",
            "**Ваши Discord.** Плитка для каждого найденного и его состояние: PhoeCord включён, не установлен, нужна починка или запуск без плагинов. Выберите нужный, затем **{gui-install-action}** или откройте его. Установлен в другом месте? **{gui-choose-folder}**",
            "**Discord'ların.** Bulunan her biri için bir kutu ve durumu: PhoeCord açık, kurulu değil, onarım gerekiyor veya eklentisiz başlıyor. Birini seç, sonra **{gui-install-action}** ya da aç. Başka bir yerde mi kurulu? **{gui-choose-folder}**",
          ],
          [
            "**{gui-dbuild-title}.** Stable or Canary, the build that will start, an update to the newest one, and the builds kept on this PC: start one, make it the default or remove it.",
            "**{gui-dbuild-title}.** Stable или Canary, сборка, которая запустится, обновление до самой новой и сборки на этом компьютере: их можно запустить, сделать основными или удалить.",
            "**{gui-dbuild-title}.** Stable veya Canary, başlayacak sürüm, en yenisine güncelleme ve bu bilgisayarda duran sürümler: birini başlat, varsayılan yap veya kaldır.",
          ],
          [
            "**Getting Phoenix.** When Phoenix is not on the computer, the tab offers to install it.",
            "**Получить Phoenix.** Если Phoenix на компьютере нет, вкладка предлагает его поставить.",
            "**Phoenix'i edinmek.** Bilgisayarda Phoenix yoksa sekme onu kurmayı önerir.",
          ],
          [
            "**{gui-repair}** puts back what is missing: the certificate, the shortcut, the autostart. **{gui-uninstall}** undoes everything: [Uninstalling](/guides/uninstall-phoecord).",
            "**{gui-repair}** возвращает то, чего не хватает: сертификат, ярлык, автозапуск. **{gui-uninstall}** отменяет всё: [Удаление](/guides/uninstall-phoecord).",
            "**{gui-repair}** eksik olanı geri koyar: sertifika, kısayol, otomatik başlatma. **{gui-uninstall}** her şeyi geri alır: [Kaldırma](/guides/uninstall-phoecord).",
          ],
          [
            "**Logs** (Windows and macOS): **{gui-logs-verbose}** and **{gui-logs-collect}**: [Collecting logs](/guides/collect-logs).",
            "**Логи** (Windows и macOS): **{gui-logs-verbose}** и **{gui-logs-collect}**: [Как собрать логи](/guides/collect-logs).",
            "**Günlükler** (Windows ve macOS): **{gui-logs-verbose}** ve **{gui-logs-collect}**: [Günlükleri toplamak](/guides/collect-logs).",
          ],
        ] },
      ],
    },
    {
      id: "tab-plugins",
      title: "{gui-tab-plugins}",
      blocks: [
        { ul: [
          [
            "A switch for each plugin, with a search. Plugins you added yourself stand above the built-in ones. Settings of a plugin are on its card in Discord Phoenix or in `config.toml`.",
            "Переключатель для каждого плагина и поиск. Плагины, которые вы добавили сами, стоят над встроенными. Настройки плагина находятся в его карточке в Discord Phoenix или в `config.toml`.",
            "Her eklenti için bir anahtar ve arama. Kendi eklediklerin yerleşiklerin üstünde durur. Bir eklentinin ayarları Discord Phoenix'teki kartında veya `config.toml` dosyasındadır.",
          ],
          [
            "**Adding a plugin:** **{gui-plugins-from-file}** (a .zip or a folder), **{gui-plugins-from-link}** (`https` only), or drop it on the window. Before it is installed you see which events it reads, what it may do and which sites it connects to.",
            "**Добавить плагин:** **{gui-plugins-from-file}** (.zip или папка), **{gui-plugins-from-link}** (только `https`) или перетащите его на окно. До установки видно, какие события он читает, что может и с какими сайтами соединяется.",
            "**Eklenti eklemek:** **{gui-plugins-from-file}** (.zip veya klasör), **{gui-plugins-from-link}** (yalnızca `https`) ya da pencereye sürükle. Kurulmadan önce hangi olayları okuduğunu, neler yapabildiğini ve hangi sitelere bağlandığını görürsün.",
          ],
          [
            "**{gui-plugins-browse}:** plugins other people published in PhoeCord's catalog, with their updates.",
            "**{gui-plugins-browse}:** плагины, которые другие люди опубликовали в каталоге PhoeCord, и их обновления.",
            "**{gui-plugins-browse}:** başkalarının PhoeCord kataloğunda yayımladığı eklentiler ve güncellemeleri.",
          ],
          [
            "**{gui-plugins-vencord}** and **{gui-plugins-export}** / **{gui-plugins-import}:** [Moving your settings](/wiki/updates#plugin-list).",
            "**{gui-plugins-vencord}** и **{gui-plugins-export}** / **{gui-plugins-import}:** [Перенос настроек](/wiki/updates#plugin-list).",
            "**{gui-plugins-vencord}** ve **{gui-plugins-export}** / **{gui-plugins-import}:** [Ayarlarını taşımak](/wiki/updates#plugin-list).",
          ],
        ] },
      ],
    },
    {
      id: "tab-themes",
      title: "{gui-tab-themes}",
      blocks: [
        { ul: [
          [
            "**PhoeCord's themes**, with a button to apply one and one to open it in the editor, and a field to install a theme from a link.",
            "**Темы PhoeCord** с кнопками «применить» и «открыть в редакторе» и поле, чтобы поставить тему по ссылке.",
            "**PhoeCord temaları**, uygulama ve düzenleyicide açma düğmeleriyle, ve bağlantıdan tema kurmak için bir alan.",
          ],
          [
            "**The theme editor:** colours, fonts and sizes, a background, corners and buttons, effects, with a live preview. **{gui-theme-presets}** give a whole look in a click, **{gui-theme-surprise}** makes a random one.",
            "**Редактор тем:** цвета, шрифты и размеры, фон, скругления и кнопки, эффекты, всё с живым просмотром. **{gui-theme-presets}** дают готовый вид одним нажатием, **{gui-theme-surprise}** собирает случайный.",
            "**Tema düzenleyici:** renkler, yazı tipleri ve boyutları, arka plan, köşeler ve düğmeler, efektler; hepsi canlı önizlemeyle. **{gui-theme-presets}** tek tıkla bütün bir görünüm verir, **{gui-theme-surprise}** rastgele bir tane yapar.",
          ],
          [
            "**What you made** can be saved to PhoeCord, exported as CSS for Vencord or Vesktop, or saved as a project (`.pds.json`) to go on later, here or in PDSTheme.",
            "**Что получилось**, можно сохранить в PhoeCord, выгрузить в CSS для Vencord или Vesktop или сохранить проектом (`.pds.json`), чтобы продолжить потом, здесь или в PDSTheme.",
            "**Yaptığın temayı** PhoeCord'a kaydedebilir, Vencord veya Vesktop için CSS olarak dışa aktarabilir ya da sonra burada veya PDSTheme'de sürdürmek için proje (`.pds.json`) olarak saklayabilirsin.",
          ],
        ] },
        { p: ["How themes work: [Themes](/wiki/themes).", "Как устроены темы: [Темы](/wiki/themes).", "Temalar nasıl çalışır: [Temalar](/wiki/themes)."] },
      ],
    },
    {
      id: "tab-settings",
      title: "{gui-tab-settings}",
      blocks: [
        { table: {
          head: [["Setting", "Настройка", "Ayar"], ["What it does", "Что делает", "Ne yapar"]],
          rows: [
            ["{gui-settings-lang}", ["The language of this window and PhoeCord's messages: English, Russian, Polish, Spanish or Turkish.", "Язык этого окна и сообщений PhoeCord: английский, русский, польский, испанский или турецкий.", "Bu pencerenin ve PhoeCord mesajlarının dili: İngilizce, Rusça, Lehçe, İspanyolca veya Türkçe."]],
            ["{gui-settings-motion}", ["Turns off the window's animations.", "Отключает анимации в окне.", "Penceredeki animasyonları kapatır."]],
            ["{gui-settings-sounds}", ["The theme editor's click and success sounds.", "Звуки щелчков и успеха в редакторе тем.", "Tema düzenleyicinin tıklama ve başarı sesleri."]],
            ["{gui-settings-gate-only}", ["When Discord Phoenix starts without plugins: [more](/wiki/launch#gate-only).", "Когда Discord Phoenix запускается без плагинов: [подробнее](/wiki/launch#gate-only).", "Discord Phoenix'in ne zaman eklentisiz başlayacağı: [ayrıntı](/wiki/launch#gate-only)."]],
            ["{phoenix-pc-safe-mode}", ["One start with plugins off after two crashes in a row, on by default: [more](/wiki/launch#safe-mode).", "Один запуск без плагинов после двух сбоев подряд, по умолчанию включено: [подробнее](/wiki/launch#safe-mode).", "Art arda iki çökmeden sonra eklentisiz bir başlatma, varsayılan olarak açık: [ayrıntı](/wiki/launch#safe-mode)."]],
            ["{gui-settings-update}", ["Automatic updates (on by default) and a check right now: [more](/wiki/updates).", "Автоматические обновления (включены по умолчанию) и проверка прямо сейчас: [подробнее](/wiki/updates).", "Otomatik güncellemeler (varsayılan olarak açık) ve hemen denetleme: [ayrıntı](/wiki/updates)."]],
            [["{gui-settings-discord-autostart} (Windows)", "{gui-settings-discord-autostart} (Windows)", "{gui-settings-discord-autostart} (Windows)"], ["Opens Discord through PhoeCord when you sign in, on by default.", "Открывает Discord через PhoeCord при входе в систему, по умолчанию включено.", "Oturum açınca Discord'u PhoeCord üzerinden açar, varsayılan olarak açık."]],
            [["{gui-settings-desktop-shortcut} (Windows)", "{gui-settings-desktop-shortcut} (Windows)", "{gui-settings-desktop-shortcut} (Windows)"], ["Keeps the shortcut on the desktop too. Switch it off before you delete the shortcut, or it comes back.", "Держит ярлык и на рабочем столе. Выключите, прежде чем удалять ярлык, иначе он вернётся.", "Kısayolu masaüstünde de tutar. Kısayolu silmeden önce kapat, yoksa geri gelir."]],
            ["{gui-settings-upstream}", ["For your own VPN or proxy program: the address PhoeCord sends its connections through, `socks5://host:port` or `http://host:port`. Empty means direct.", "Для своего VPN или прокси: адрес, через который PhoeCord ведёт соединения, `socks5://host:port` или `http://host:port`. Пусто значит напрямую.", "Kendi VPN veya proxy programın için: PhoeCord'un bağlantılarını göndereceği adres, `socks5://host:port` veya `http://host:port`. Boşsa doğrudan bağlanır."]],
            ["{gui-settings-files}", ["Opens the data folder and the settings folder: [Files](/wiki/files).", "Открывает папку данных и папку настроек: [Файлы](/wiki/files).", "Veri klasörünü ve ayar klasörünü açar: [Dosyalar](/wiki/files)."]],
          ],
        } },
      ],
    },
    {
      id: "tab-bypass",
      title: "{gui-tab-bypass}",
      blocks: [
        { p: [
          "For networks that block Discord. Off until you switch it on: [Blocked networks](/wiki/bypass).",
          "Для сетей, где Discord заблокирован. Выключено, пока вы не включите: [Сети с блокировкой](/wiki/bypass).",
          "Discord'u engelleyen ağlar için. Sen açana kadar kapalıdır: [Engelli ağlar](/wiki/bypass).",
        ] },
      ],
    },
    {
      id: "tab-about",
      title: "{gui-tab-about}",
      blocks: [
        { p: [
          "The version, the source code, a link to report a problem, the terms of use and the credits.",
          "Версия, исходный код, ссылка, чтобы сообщить о проблеме, условия использования и авторы.",
          "Sürüm, kaynak kod, sorun bildirme bağlantısı, kullanım koşulları ve emeği geçenler.",
        ] },
      ],
    },
    {
      id: "portable",
      title: "PhoeCord Portable",
      blocks: [
        { p: [
          "A separate download for Windows that keeps PhoeCord, its settings, Discord Phoenix and your sign-in in one folder, for example on a USB stick: [phoecord-portable](https://github.com/phoecord/phoecord-portable). A file `portable.txt` beside the program or one folder up is what makes it portable.",
          "Отдельная загрузка для Windows: PhoeCord, его настройки, Discord Phoenix и ваш вход лежат в одной папке, например на флешке: [phoecord-portable](https://github.com/phoecord/phoecord-portable). Портативным его делает файл `portable.txt` рядом с программой или на папку выше.",
          "Windows için ayrı bir indirme: PhoeCord'u, ayarlarını, Discord Phoenix'i ve oturumunu tek bir klasörde, örneğin bir USB bellekte tutar: [phoecord-portable](https://github.com/phoecord/phoecord-portable). Onu taşınabilir yapan, programın yanındaki veya bir üst klasördeki `portable.txt` dosyasıdır.",
        ] },
        { ul: [
          [
            "The one thing left on the PC is PhoeCord's certificate, which Windows asks about once per computer.",
            "На компьютере остаётся только сертификат PhoeCord, о нём Windows спрашивает один раз на компьютер.",
            "Bilgisayarda kalan tek şey PhoeCord'un sertifikasıdır, Windows bunu bilgisayar başına bir kez sorar.",
          ],
          [
            "It does not open at sign-in, and AppIcon does not work in it.",
            "При входе в систему он не открывается, и AppIcon в нём не работает.",
            "Oturum açınca açılmaz ve AppIcon onda çalışmaz.",
          ],
        ] },
      ],
    },
  ],
};
