import { CANARY, MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";
import { DOCS, REPO, type TPage } from "./types.ts";

const stable = [STABLE, ...STABLE_OLDER];

export const PAGE: TPage = {
  slug: "start",
  group: "start",
  title: ["What PhoeCord is and where it works", "Что такое PhoeCord и где он работает", "PhoeCord nedir ve nerede çalışır"],
  short: ["About PhoeCord", "О PhoeCord", "PhoeCord hakkında"],
  lead: [
    "What PhoeCord adds to Discord, what works on which system, and which Discord builds it supports.",
    "Что PhoeCord добавляет в Discord, что работает на какой системе и какие сборки Discord поддерживаются.",
    "PhoeCord'un Discord'a ne eklediği, hangi sistemde neyin çalıştığı ve hangi Discord sürümlerini desteklediği.",
  ],
  description: [
    "What PhoeCord adds to Discord Phoenix and the ordinary Discord, what works on Windows, Linux and macOS, and the supported builds.",
    "Что PhoeCord добавляет в Discord Phoenix и обычный Discord, что работает на Windows, Linux и macOS и какие сборки поддерживаются.",
    "PhoeCord'un Discord Phoenix'e ve normal Discord'a ne eklediği, Windows, Linux ve macOS'ta neyin çalıştığı, desteklenen sürümler.",
  ],
  sections: [
    {
      id: "overview",
      title: ["What PhoeCord is", "Что такое PhoeCord", "PhoeCord nedir"],
      blocks: [
        { p: [
          "PhoeCord adds plugins and themes to Discord's native desktop client (Project Phoenix, built with Rust and GPUI) and to the Discord you use today. It is free and open source under GPL-3.0-or-later, has no telemetry and needs no account.",
          "PhoeCord добавляет плагины и темы в нативный клиент Discord для компьютера (Project Phoenix, написан на Rust и GPUI) и в Discord, которым вы пользуетесь сейчас. Бесплатно, открытый код под GPL-3.0-or-later, без телеметрии и без аккаунта.",
          "PhoeCord, Discord'un yerel masaüstü istemcisine (Project Phoenix, Rust ve GPUI ile yazılmış) ve bugün kullandığın Discord'a eklenti ve tema ekler. Ücretsiz ve açık kaynaklı (GPL-3.0-or-later), telemetrisi yok, hesap istemez.",
        ] },
        { ul: [
          [
            "**Plugins:** {#built} of them are built in, most named and set up as in Vencord. Only NoTrack and GlobalBadges are on from the start, you pick the rest. The list by topic: [Plugins](/wiki/plugins).",
            "**Плагины:** встроено {#built}, большинство называется и настраивается как в Vencord. Сразу включены только NoTrack и GlobalBadges, остальное выбираете вы. Список по темам: [Плагины](/wiki/plugins).",
            "**Eklentiler:** {#built} tanesi yerleşik, çoğunun adı ve ayarları Vencord'daki gibi. Baştan yalnızca NoTrack ve GlobalBadges açıktır, gerisini sen seçersin. Konulara göre liste: [Eklentiler](/wiki/plugins).",
          ],
          [
            "**Looks:** ready themes, themes from a link, your own CSS rules, icon packs and moving backgrounds: [Themes](/wiki/themes).",
            "**Внешний вид:** готовые темы, темы по ссылке, свои правила CSS, наборы иконок и движущиеся фоны: [Темы](/wiki/themes).",
            "**Görünüm:** hazır temalar, bağlantıdan temalar, kendi CSS kuralların, simge paketleri ve hareketli arka planlar: [Temalar](/wiki/themes).",
          ],
          [
            "**A window of its own** to install, update and remove PhoeCord, and settings pages inside Discord Phoenix: [The PhoeCord window](/wiki/window), [Pages in Discord](/wiki/settings).",
            "**Своё окно** для установки, обновления и удаления PhoeCord и страницы настроек внутри Discord Phoenix: [Окно PhoeCord](/wiki/window), [Страницы в Discord](/wiki/settings).",
            "**Kendi penceresi:** PhoeCord'u kurmak, güncellemek ve kaldırmak için; ayrıca Discord Phoenix'in içinde ayar sayfaları: [PhoeCord penceresi](/wiki/window), [Discord'daki sayfalar](/wiki/settings).",
          ],
          [
            "**Extras:** a way through on networks that block Discord ([Blocked networks](/wiki/bypass)) and a command line ([Commands](/wiki/commands)).",
            "**И ещё:** путь к Discord в сетях, где он заблокирован ([Сети с блокировкой](/wiki/bypass)), и командная строка ([Команды](/wiki/commands)).",
            "**Ek olarak:** Discord'u engelleyen ağlarda bir yol ([Engelli ağlar](/wiki/bypass)) ve komut satırı ([Komutlar](/wiki/commands)).",
          ],
        ] },
        { p: [
          `Phoenix is a compiled program: it has no JavaScript a mod could change, so Vencord's way does not work there. PhoeCord does the job in two layers, and a Discord update can break at most the smaller one. More: [How it works](/wiki/how-it-works). What changed in each version: [releases](${REPO}/releases).`,
          `Phoenix скомпилирован: в нём нет JavaScript, который мог бы поменять мод, поэтому способ Vencord там не работает. PhoeCord делает это в два слоя, и обновление Discord может сломать самое большее меньший из них. Подробнее: [Как это работает](/wiki/how-it-works). Что нового в каждой версии: [релизы](${REPO}/releases).`,
          `Phoenix derlenmiş bir programdır: içinde bir modun değiştirebileceği JavaScript yoktur, Vencord'un yöntemi orada işlemez. PhoeCord işi iki katmanda yapar ve bir Discord güncellemesi en fazla küçüğünü bozabilir. Daha fazlası: [Nasıl çalışır](/wiki/how-it-works). Her sürümde ne değişti: [sürümler](${REPO}/releases).`,
        ] },
        { table: {
          head: [[
            "Layer",
            "Слой",
            "Katman",
          ], [
            "What it is",
            "Что это",
            "Nedir",
          ], [
            "If an update breaks it",
            "Если обновление его сломало",
            "Bir güncelleme bozarsa",
          ]],
          rows: [
            [[
              "**Network**",
              "**Сеть**",
              "**Ağ**",
            ], [
              "A local proxy rewrites Discord's REST and Gateway traffic. Most plugins live here",
              "Локальный прокси переписывает REST- и Gateway-трафик Discord. Здесь живёт большинство плагинов",
              "Yerel bir proxy, Discord'un REST ve Gateway trafiğini değiştirir. Eklentilerin çoğu burada",
            ], [
              "Rarely breaks. Fixed in the proxy's codec, not in plugins",
              "Ломается редко. Чинится в кодеке прокси, а не в плагинах",
              "Nadiren bozulur. Eklentilerde değil, proxy'nin codec'inde düzeltilir",
            ]],
            [[
              "**UI**",
              "**UI**",
              "**Arayüz**",
            ], [
              "A small in-process loader: themes, settings pages, on-screen plugins, menu entries",
              "Небольшой загрузчик внутри процесса: темы, страницы настроек, плагины на экране, пункты меню",
              "İstemcinin içinde çalışan küçük bir yükleyici: temalar, ayar sayfaları, ekranda görünen eklentiler, menü girdileri",
            ], [
              "Only the UI turns off: Discord opens gate-only, without plugins, until a PhoeCord update supports the build",
              "Отключается только UI: Discord открывается только с обходом, без плагинов, пока обновление PhoeCord не поддержит сборку",
              "Yalnızca arayüz kapanır: bir PhoeCord güncellemesi o sürümü destekleyene kadar Discord gate-only, yani eklentisiz açılır",
            ]],
            [[
              "**Plugins**",
              "**Плагины**",
              "**Eklentiler**",
            ], [
              "One Plugin API; built-in Rust plugins and sandboxed WASM packages from third parties",
              "Один Plugin API; встроенные плагины на Rust и сторонние WASM-пакеты в песочнице",
              "Tek bir Plugin API; yerleşik Rust eklentileri ve başkalarının korumalı alanda çalışan WASM paketleri",
            ], [
              "Frozen at v1, so old plugins keep loading",
              "Заморожен на v1, старые плагины продолжают загружаться",
              "v1'de donduruldu, yani eski eklentiler yüklenmeye devam eder",
            ]],
          ],
        } },
      ],
    },
    {
      id: "quick-start",
      title: ["Quick start", "Быстрый старт", "Hızlı başlangıç"],
      blocks: [
        { ol: [
          [
            "[Download](/download) the installer and run it, then press **{gui-install-action}** in its window. Every step, also for Linux and Mac: [Installing PhoeCord](/guides/install-phoecord).",
            "[Скачайте](/download) установщик, запустите его и нажмите в окне **{gui-install-action}**. Все шаги, в том числе для Linux и Mac: [Установка PhoeCord](/guides/install-phoecord).",
            "Kurulum dosyasını [indir](/download), çalıştır ve penceresinde **{gui-install-action}** düğmesine bas. Linux ve Mac dahil bütün adımlar: [PhoeCord'u kurmak](/guides/install-phoecord).",
          ],
          [
            "Always start Discord through PhoeCord: with the **Discord Phoenix (PhoeCord)** shortcut or the window's button.",
            "Всегда запускайте Discord через PhoeCord: ярлыком **Discord Phoenix (PhoeCord)** или кнопкой в окне.",
            "Discord'u her zaman PhoeCord üzerinden başlat: **Discord Phoenix (PhoeCord)** kısayoluyla veya penceredeki düğmeyle.",
          ],
          [
            "Switch plugins on: on the window's **{gui-tab-plugins}** tab or on the **{phoenix-sidebar-plugins}** page in Discord's settings.",
            "Включите плагины: на вкладке **{gui-tab-plugins}** в окне или на странице **{phoenix-sidebar-plugins}** в настройках Discord.",
            "Eklentileri aç: penceredeki **{gui-tab-plugins}** sekmesinde veya Discord ayarlarındaki **{phoenix-sidebar-plugins}** sayfasında.",
          ],
        ] },
        { note: [
          "Client mods break Discord's Terms of Service. Your account could be limited or banned: use PhoeCord at your own risk.",
          "Моды клиента нарушают Условия использования Discord. Аккаунт могут ограничить или забанить: используйте PhoeCord на свой риск.",
          "İstemci modları Discord'un Hizmet Koşulları'nı ihlal eder. Hesabın kısıtlanabilir veya banlanabilir: PhoeCord'u kullanmanın riski sana aittir.",
        ] },
      ],
    },
    {
      id: "systems",
      title: ["What works where", "Что где работает", "Ne nerede çalışır"],
      blocks: [
        { p: [
          "The first three columns are Discord Phoenix. The last one is the ordinary Discord (Stable, PTB and Canary, built with Electron) on any system.",
          "Первые три столбца про Discord Phoenix. Последний про обычный Discord (Stable, PTB и Canary, на Electron) на любой системе.",
          "İlk üç sütun Discord Phoenix içindir. Sonuncusu her sistemdeki normal Discord'dur (Stable, PTB ve Canary, Electron ile yapılmış).",
        ] },
        { table: {
          head: ["", "Windows", "Linux (x86_64)", "macOS (Apple Silicon)", ["Ordinary Discord", "Обычный Discord", "Normal Discord"]],
          rows: [
            [["Plugins that work on Discord's traffic", "Плагины, которые работают с трафиком Discord", "Discord trafiğiyle çalışan eklentiler"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["yes", "да", "evet"]],
            [["Plugins that show something on screen", "Плагины, которые что-то показывают на экране", "Ekranda bir şey gösteren eklentiler"], ["yes", "да", "evet"], ["most", "большинство", "çoğu"], ["those PhoeCord finds in the Mac build", "те, для которых нужное нашлось в сборке для Mac", "PhoeCord'un Mac sürümünde bulabildikleri"], ["no", "нет", "hayır"]],
            [["PhoeCord's pages in Discord's settings", "Страницы PhoeCord в настройках Discord", "Discord ayarlarındaki PhoeCord sayfaları"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["no", "нет", "hayır"]],
            [["Themes and Quick CSS", "Темы и быстрый CSS", "Temalar ve hızlı CSS"], ["yes", "да", "evet"], ["yes, without a few rules", "да, кроме нескольких правил", "evet, birkaç kural dışında"], ["yes, without a few rules", "да, кроме нескольких правил", "evet, birkaç kural dışında"], ["no", "нет", "hayır"]],
            [["Icon packs", "Наборы иконок", "Simge paketleri"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["no", "нет", "hayır"], ["no", "нет", "hayır"]],
            [["Animated background", "Анимированный фон", "Hareketli arka plan"], ["yes", "да", "evet"], ["a still picture only", "только неподвижная картинка", "yalnızca hareketsiz resim"], ["a still picture only", "только неподвижная картинка", "yalnızca hareketsiz resim"], ["no", "нет", "hayır"]],
            [["Safe mode (since 1.6.0)", "Безопасный режим (с 1.6.0)", "Güvenli mod (1.6.0'dan beri)"], ["yes", "да", "evet"], ["after crashes, not freezes", "после сбоев, но не зависаний", "çökmelerden sonra, donmalarda değil"], ["only by hand", "только вручную", "yalnızca elle"], ["no", "нет", "hayır"]],
            [["Voice on blocked networks", "Голос в сетях с блокировкой", "Engelli ağlarda ses"], ["yes, experimental", "да, экспериментально", "evet, deneysel"], ["no", "нет", "hayır"], ["no", "нет", "hayır"], ["only on Windows with Flow", "только на Windows с Flow", "yalnızca Windows'ta Flow ile"]],
            [["The **{gui-logs-collect}** button", "Кнопка **{gui-logs-collect}**", "**{gui-logs-collect}** düğmesi"], ["yes", "да", "evet"], ["no", "нет", "hayır"], ["yes", "да", "evet"], ["as the system has it", "как на этой системе", "sistemdeki gibi"]],
            [["Discord opens at sign-in through PhoeCord", "Discord открывается при входе в систему через PhoeCord", "Oturum açınca Discord PhoeCord üzerinden açılır"], ["yes", "да", "evet"], ["no", "нет", "hayır"], ["no", "нет", "hayır"], ["only on Windows", "только на Windows", "yalnızca Windows'ta"]],
          ],
        } },
        { p: [
          "Each plugin's page says where it works. A plugin that has a part switched off on your Discord build says so on its card.",
          "На странице каждого плагина написано, где он работает. Если на вашей сборке Discord часть плагина выключена, об этом говорит его карточка.",
          "Her eklentinin sayfası nerede çalıştığını yazar. Discord sürümünde bir bölümü kapalı olan eklenti bunu kartında söyler.",
        ] },
      ],
    },
    {
      id: "requirements",
      title: ["Systems and Discord builds", "Системы и сборки Discord", "Sistemler ve Discord sürümleri"],
      blocks: [
        { table: {
          head: [[
            "System",
            "Система",
            "Sistem",
          ], [
            "Supported",
            "Поддерживается",
            "Desteklenen",
          ], [
            "Package",
            "Пакет",
            "Paket",
          ]],
          rows: [
            ["Windows", [
              "Windows 10 and 11, x64",
              "Windows 10 и 11, x64",
              "Windows 10 ve 11, x64",
            ], [
              "`PhoeCord_<version>_x64-setup.exe`",
              "`PhoeCord_<версия>_x64-setup.exe`",
              "`PhoeCord_<version>_x64-setup.exe`",
            ]],
            ["macOS", [
              "macOS 13 Ventura or later; Apple Silicon only (Intel Macs build from source since 0.10.1)",
              "macOS 13 Ventura и новее; только Apple Silicon (на Intel Mac с 0.10.1 сборка из исходников)",
              "macOS 13 Ventura veya daha yenisi; yalnızca Apple Silicon (Intel işlemcili Mac'lerde 0.10.1'den beri kaynak koddan derlemek gerekiyor)",
            ], "`..._aarch64.dmg`"],
            ["Linux", "x86_64", [
              "`..._amd64.deb` (Debian, Ubuntu, Mint), `..._x86_64.rpm` (Fedora, openSUSE), or the CLI archive",
              "`..._amd64.deb` (Debian, Ubuntu, Mint), `..._x86_64.rpm` (Fedora, openSUSE) или архив CLI",
              "`..._amd64.deb` (Debian, Ubuntu, Mint), `..._x86_64.rpm` (Fedora, openSUSE) veya komut satırı arşivi",
            ]],
          ],
        } },
        { ul: [
          [
            `**Phoenix on Windows:** Stable ${STABLE}, also the early-access one; ${list(STABLE_OLDER, "en")} work too. Canary ${list(CANARY, "en")}.`,
            `**Phoenix на Windows:** Stable ${STABLE}, это и ранний доступ; ${list(STABLE_OLDER, "ru")} тоже работают. Canary ${list(CANARY, "ru")}.`,
            `**Windows'ta Phoenix:** Stable ${STABLE}, erken erişim sürümü de budur; ${list(STABLE_OLDER, "tr")} da çalışır. Canary ${list(CANARY, "tr")}.`,
          ],
          [
            `**Phoenix on Linux (x86_64):** Stable ${list(stable, "en")}.`,
            `**Phoenix на Linux (x86_64):** Stable ${list(stable, "ru")}.`,
            `**Linux'ta Phoenix (x86_64):** Stable ${list(stable, "tr")}.`,
          ],
          [
            `**Phoenix on macOS (Apple Silicon):** Stable ${list(MACOS, "en")}.`,
            `**Phoenix на macOS (Apple Silicon):** Stable ${list(MACOS, "ru")}.`,
            `**macOS'ta Phoenix (Apple Silicon):** Stable ${list(MACOS, "tr")}.`,
          ],
          [
            "**A newer build** usually works at once. Where PhoeCord does not find what it needs, Discord opens without plugins until PhoeCord is updated: [{gui-settings-gate-only}](/wiki/launch#gate-only). Development builds are not supported.",
            "**Более новая сборка** обычно работает сразу. Если PhoeCord не находит в ней нужное, Discord открывается без плагинов до обновления PhoeCord: [{gui-settings-gate-only}](/wiki/launch#gate-only). Сборки Development не поддерживаются.",
            "**Daha yeni bir sürüm** genellikle hemen çalışır. PhoeCord gerekeni bulamazsa Discord, PhoeCord güncellenene kadar eklentisiz açılır: [{gui-settings-gate-only}](/wiki/launch#gate-only). Development sürümleri desteklenmez.",
          ],
          [
            "**Linux needs** NSS `certutil`, so that Discord trusts the local certificate, and Phoenix needs `libxkbcommon-x11`.",
            "**На Linux нужны** NSS `certutil`, чтобы Discord доверял локальному сертификату, а для Phoenix ещё `libxkbcommon-x11`.",
            "**Linux'ta** Discord'un yerel sertifikaya güvenmesi için NSS `certutil`, Phoenix için de `libxkbcommon-x11` gerekir.",
          ],
        ] },
      ],
    },
    {
      id: "electron",
      title: ["The ordinary Discord", "Обычный Discord", "Normal Discord"],
      blocks: [
        { p: [
          "The Discord most people use is built with Electron. PhoeCord works on its traffic there, so {#network} plugins work in full and {#mixed} more with the part that changes data. Themes, PhoeCord's pages, menu entries and everything drawn on screen need Discord Phoenix. Switch plugins on in the PhoeCord window or with `phoecord enable`.",
          "Discord, которым пользуется большинство, сделан на Electron. Там PhoeCord работает с его трафиком, поэтому {#network} плагинов работают целиком и ещё {#mixed} той частью, которая меняет данные. Темам, страницам PhoeCord, пунктам меню и всему, что рисуется на экране, нужен Discord Phoenix. Плагины включаются в окне PhoeCord или командой `phoecord enable`.",
          "Çoğu kişinin kullandığı Discord Electron ile yapılmıştır. PhoeCord orada onun trafiğiyle çalışır; {#network} eklenti tamamen, {#mixed} tanesi de veriyi değiştiren bölümüyle çalışır. Temalar, PhoeCord sayfaları, menü satırları ve ekrana çizilen her şey Discord Phoenix ister. Eklentileri PhoeCord penceresinden veya `phoecord enable` ile aç.",
        ] },
        { p: [
          "How to get Phoenix: [Getting Discord Phoenix](/guides/get-discord-phoenix).",
          "Как получить Phoenix: [Как получить Discord Phoenix](/guides/get-discord-phoenix).",
          "Phoenix nasıl alınır: [Discord Phoenix'i edinmek](/guides/get-discord-phoenix).",
        ] },
      ],
    },
    {
      id: "docs",
      title: ["Where to read more", "Где почитать ещё", "Daha fazlası nerede"],
      blocks: [
        { ul: [
          ["Steps for one task, and short answers: [Guides](/guides).", "Шаги для одной задачи и короткие ответы: [Инструкции](/guides).", "Tek bir iş için adımlar ve kısa cevaplar: [Rehberler](/guides)."],
          ["Every plugin with its settings: [Plugins](/plugins).", "Каждый плагин со своими настройками: [Плагины](/plugins).", "Ayarlarıyla birlikte her eklenti: [Eklentiler](/plugins)."],
          [`For developers, in English: [the repository's documents](${DOCS}/README.md).`, `Для разработчиков, на английском: [документы репозитория](${DOCS}/README.md).`, `Geliştiriciler için, İngilizce: [depodaki belgeler](${DOCS}/README.md).`],
        ] },
      ],
    },
  ],
};
