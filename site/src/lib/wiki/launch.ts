import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "launch",
  group: "use",
  title: ["Starting Discord", "Запуск Discord", "Discord'u başlatmak"],
  lead: [
    "How PhoeCord starts Discord, which Phoenix it starts, and the modes for when something is wrong: safe mode and gate-only.",
    "Как PhoeCord запускает Discord, какой именно Phoenix, и какие есть режимы на случай проблем: безопасный и «только с обходом».",
    "PhoeCord Discord'u nasıl başlatır, hangi Phoenix'i başlatır ve bir sorun olduğunda hangi modlar vardır: güvenli mod ve gate-only.",
  ],
  description: [
    "Starting Discord through PhoeCord: the shortcut, Phoenix Stable and Canary builds, opening at sign-in, safe mode and gate-only start.",
    "Запуск Discord через PhoeCord: ярлык, сборки Phoenix Stable и Canary, открытие при входе в систему, безопасный режим и запуск только с обходом.",
    "Discord'u PhoeCord üzerinden başlatmak: kısayol, Phoenix Stable ve Canary sürümleri, oturum açınca açılma, güvenli mod ve gate-only başlatma.",
  ],
  sections: [
    {
      id: "launch",
      title: ["Through PhoeCord, always", "Всегда через PhoeCord", "Her zaman PhoeCord üzerinden"],
      blocks: [
        { p: [
          "Plugins and themes are there only when PhoeCord started Discord. Close Discord completely first, also in the tray, then use one of these:",
          "Плагины и темы есть, только если Discord запустил PhoeCord. Сначала полностью закройте Discord, в том числе в трее, а потом выберите любой способ:",
          "Eklentiler ve temalar yalnızca Discord'u PhoeCord başlattığında vardır. Önce Discord'u sistem tepsisi dahil tamamen kapat, sonra bunlardan birini kullan:",
        ] },
        { ul: [
          [
            "**The shortcut** PhoeCord made: **Discord Phoenix (PhoeCord)**, or **Discord Canary (PhoeCord)** and so on. It is in the Start menu, in the Linux app menu, or on a Mac in your own **Applications** folder.",
            "**Ярлык**, который создал PhoeCord: **Discord Phoenix (PhoeCord)**, **Discord Canary (PhoeCord)** и так далее. Он в меню «Пуск», в меню приложений Linux или на Mac в вашей личной папке **Программы**.",
            "PhoeCord'un yaptığı **kısayol**: **Discord Phoenix (PhoeCord)**, **Discord Canary (PhoeCord)** gibi. Başlat menüsünde, Linux uygulama menüsünde veya Mac'te kendi **Uygulamalar** klasöründedir.",
          ],
          [
            "**The button** on the PhoeCord window's **{gui-tab-install}** tab.",
            "**Кнопка** на вкладке **{gui-tab-install}** в окне PhoeCord.",
            "PhoeCord penceresinin **{gui-tab-install}** sekmesindeki **düğme**.",
          ],
          [
            "**The terminal:** `phoecord launch`.",
            "**Терминал:** `phoecord launch`.",
            "**Terminal:** `phoecord launch`.",
          ],
        ] },
        { p: [
          "Restarting Discord from inside goes through PhoeCord too: Ctrl+R on Windows, or **{phoenix-pc-restart}** on PhoeCord's page in Discord's settings. Discord's own shortcut, the Dock and Finder start it without PhoeCord.",
          "Перезапуск изнутри Discord тоже идёт через PhoeCord: Ctrl+R на Windows или **{phoenix-pc-restart}** на странице PhoeCord в настройках Discord. Собственный ярлык Discord, Dock и Finder запускают его без PhoeCord.",
          "Discord'u içinden yeniden başlatmak da PhoeCord üzerinden olur: Windows'ta Ctrl+R veya Discord ayarlarındaki PhoeCord sayfasında **{phoenix-pc-restart}**. Discord'un kendi kısayolu, Dock ve Finder onu PhoeCord olmadan başlatır.",
        ] },
        { code: [
          "phoecord launch                      # one client installed\nphoecord launch --channel canary     # stable | ptb | canary | phoenix\nphoecord launch --channel phoenix --release canary --build latest   # Phoenix: stable (default) | canary\nphoecord phoenix install             # no Phoenix yet\nphoecord launch --channel phoenix --transport proxy",
          "phoecord launch                      # установлен один клиент\nphoecord launch --channel canary     # stable | ptb | canary | phoenix\nphoecord launch --channel phoenix --release canary --build latest   # Phoenix: stable (default) | canary\nphoecord phoenix install             # no Phoenix yet\nphoecord launch --channel phoenix --transport proxy",
          "phoecord launch                      # tek bir istemci kurulu\nphoecord launch --channel canary     # stable | ptb | canary | phoenix\nphoecord launch --channel phoenix --release canary --build latest   # Phoenix: stable (varsayılan) | canary\nphoecord phoenix install             # henüz Phoenix yoksa\nphoecord launch --channel phoenix --transport proxy",
        ] },
        { ul: [
          [
            "With several clients installed and no `--channel`, `launch` lists them and stops: it never picks silently.",
            "Если клиентов несколько и `--channel` не указан, `launch` покажет список и остановится: он никогда не выбирает молча.",
            "Birden fazla istemci kuruluysa ve `--channel` verilmemişse `launch` onları listeler ve durur: hiçbir zaman sana sormadan seçmez.",
          ],
          [
            "`phoecord setup --channel canary` adds a Start-menu shortcut \"Discord Canary (PhoeCord)\"; `uninstall` removes it.",
            "`phoecord setup --channel canary` добавляет ярлык в меню «Пуск» «Discord Canary (PhoeCord)»; `uninstall` его убирает.",
            "`phoecord setup --channel canary` Başlat menüsüne \"Discord Canary (PhoeCord)\" kısayolunu ekler, `uninstall` onu kaldırır.",
          ],
          [
            "If the proxy already runs (autostart), `launch` just starts the client with the proxy flag.",
            "Если прокси уже работает (автозапуск), `launch` просто запускает клиент с флагом прокси.",
            "Proxy zaten çalışıyorsa (otomatik başlatma) `launch` yalnızca istemciyi proxy seçeneğiyle başlatır.",
          ],
          [
            "macOS needs 13 (Ventura) or later: the client is started with `open -n -a`.",
            "В macOS нужна версия 13 (Ventura) и новее: клиент запускается через `open -n -a`.",
            "macOS 13 (Ventura) veya daha yenisi gerekir: istemci `open -n -a` ile başlatılır.",
          ],
        ] },
      ],
    },
    {
      id: "sign-in",
      title: ["When the computer starts", "При включении компьютера", "Bilgisayar açılınca"],
      blocks: [
        { p: [
          "On Windows PhoeCord takes the place of Discord's own start-up entry, so Discord opens through PhoeCord when you sign in. Switch it on the window's **{gui-tab-settings}** tab or with `phoecord autostart discord on|off`. Switched off, or after uninstalling, Discord's own entry is put back as it was. On every system PhoeCord's small local proxy starts at sign-in.",
          "На Windows PhoeCord встаёт на место записи автозапуска самого Discord, поэтому при входе в систему Discord открывается через PhoeCord. Переключается на вкладке **{gui-tab-settings}** в окне или командой `phoecord autostart discord on|off`. После выключения или удаления запись Discord возвращается такой, какой была. На любой системе при входе запускается маленький локальный прокси PhoeCord.",
          "Windows'ta PhoeCord, Discord'un kendi başlangıç girdisinin yerine geçer; oturum açınca Discord PhoeCord üzerinden açılır. Penceredeki **{gui-tab-settings}** sekmesinden veya `phoecord autostart discord on|off` ile değiştir. Kapatınca veya PhoeCord'u kaldırınca Discord'un girdisi eski haline döner. Her sistemde PhoeCord'un küçük yerel proxy'si oturum açılınca başlar.",
        ] },
      ],
    },
    {
      id: "phoenix-builds",
      title: ["Which Phoenix starts", "Какой Phoenix запускается", "Hangi Phoenix başlar"],
      blocks: [
        { p: [
          "PhoeCord follows one release of Phoenix, **Stable** by default or **Canary**. The **{gui-dbuild-title}** card on the window's **{gui-tab-install}** tab picks the release, shows the build that will start and updates it in a click. Nothing replaces the Discord you installed: new builds are kept beside it.",
          "PhoeCord следит за одним выпуском Phoenix: по умолчанию **Stable** или **Canary**. Карточка **{gui-dbuild-title}** на вкладке **{gui-tab-install}** выбирает выпуск, показывает сборку, которая запустится, и обновляет её одним нажатием. Установленный вами Discord ничто не заменяет: новые сборки лежат рядом.",
          "PhoeCord tek bir Phoenix sürüm kanalını takip eder: varsayılan **Stable** veya **Canary**. Penceredeki **{gui-tab-install}** sekmesinde bulunan **{gui-dbuild-title}** kartı kanalı seçer, başlayacak sürümü gösterir ve tek tıkla günceller. Kurduğun Discord'un yerine bir şey geçmez: yeni sürümler yanında durur.",
        ] },
        { ul: [
          [
            "**Early-access Phoenix** from Discord is updated by Discord itself. PhoeCord just starts the newest one.",
            "**Phoenix раннего доступа** обновляет сам Discord. PhoeCord просто запускает самый новый.",
            "Discord'un verdiği **erken erişim Phoenix'i** Discord'un kendisi günceller. PhoeCord yalnızca en yenisini başlatır.",
          ],
          [
            "**A Phoenix PhoeCord installed** (Windows): each start looks for a newer build and downloads it in the background, checked by Discord's own SHA-256. It is used once it passes PhoeCord's check. If none passes, the newest one opens without plugins.",
            "**Phoenix, который поставил PhoeCord** (Windows): при каждом запуске ищется более новая сборка и скачивается в фоне, с проверкой по SHA-256 самого Discord. Она включается, когда пройдёт проверку PhoeCord. Если не прошла ни одна, самая новая открывается без плагинов.",
            "**PhoeCord'un kurduğu Phoenix** (Windows): her başlatmada daha yeni bir sürüm aranır ve arka planda indirilir, Discord'un kendi SHA-256 değeriyle doğrulanır. PhoeCord'un denetiminden geçince kullanılır. Hiçbiri geçmezse en yenisi eklentisiz açılır.",
          ],
          [
            "**One fixed build:** `build` under `[phoenix]` in `config.toml`, or `--build` for one start: `latest`, `installed` or a version.",
            "**Одна определённая сборка:** `build` в разделе `[phoenix]` файла `config.toml` или `--build` на один запуск: `latest`, `installed` или номер версии.",
            "**Tek bir sabit sürüm:** `config.toml` içinde `[phoenix]` altındaki `build` veya tek başlatma için `--build`: `latest`, `installed` ya da bir sürüm numarası.",
          ],
          [
            "**A build that has expired.** Discord stops a build 14 days after it was made. **{phoenix-pc-no-expiry}** on PhoeCord's page ignores that. It is off by default, and Discord may still refuse a very old build.",
            "**Сборка с истёкшим сроком.** Discord отключает сборку через 14 дней после её выпуска. Настройка **{phoenix-pc-no-expiry}** на странице PhoeCord это обходит. По умолчанию она выключена, а совсем старую сборку Discord всё равно может не пустить.",
            "**Süresi dolmuş sürüm.** Discord bir sürümü yapıldıktan 14 gün sonra durdurur. PhoeCord sayfasındaki **{phoenix-pc-no-expiry}** ayarı bunu yok sayar. Varsayılan olarak kapalıdır ve Discord çok eski bir sürümü yine reddedebilir.",
          ],
          [
            "**The access screen.** A Phoenix started through PhoeCord opens past \"This app isn't available for your account\". `access_gate = false` under `[phoenix]` leaves the screen as Discord has it. On some Mac builds there is nothing PhoeCord can answer, and the screen stays.",
            "**Экран доступа.** Phoenix, запущенный через PhoeCord, проходит мимо «This app isn't available for your account». `access_gate = false` в `[phoenix]` оставляет этот экран как у Discord. На некоторых сборках для Mac ответить за Discord не получается, и экран остаётся.",
            "**Erişim ekranı.** PhoeCord üzerinden başlatılan Phoenix, \"This app isn't available for your account\" ekranını geçer. `[phoenix]` altında `access_gate = false` bu ekranı Discord'daki gibi bırakır. Bazı Mac sürümlerinde PhoeCord'un yanıtlayabileceği bir şey yoktur ve ekran kalır.",
          ],
        ] },
        { p: [
          "No Phoenix yet? [Getting Discord Phoenix](/guides/get-discord-phoenix).",
          "Phoenix ещё нет? [Как получить Discord Phoenix](/guides/get-discord-phoenix).",
          "Henüz Phoenix yok mu? [Discord Phoenix'i edinmek](/guides/get-discord-phoenix).",
        ] },
      ],
    },
    {
      id: "safe-mode",
      title: ["Safe mode (since 1.6.0)", "Безопасный режим (с 1.6.0)", "Güvenli mod (1.6.0'dan beri)"],
      blocks: [
        { p: [
          "If Discord Phoenix crashes or freezes twice in a row right after it starts, PhoeCord starts it once with every plugin off. PhoeCord's pages stay and your settings do not change.",
          "Если Discord Phoenix два раза подряд падает или зависает сразу после запуска, PhoeCord один раз запускает его со всеми выключенными плагинами. Страницы PhoeCord остаются, настройки не меняются.",
          "Discord Phoenix açıldıktan hemen sonra art arda iki kez çöker veya donarsa PhoeCord onu bir kez bütün eklentiler kapalı olarak başlatır. PhoeCord sayfaları kalır, ayarların değişmez.",
        ] },
        { ul: [
          [
            "**What counts:** a crash, or on Windows a window that does not answer for 30 seconds, within the first 75 seconds. Both on the same Discord build and PhoeCord version, at most 3 days old. Quitting quickly, Ctrl+R, an update or the Task Manager do not count.",
            "**Что считается:** сбой, а на Windows и окно, которое не отвечает 30 секунд, в первые 75 секунд. Оба раза на одной сборке Discord и версии PhoeCord и не старше 3 дней. Быстрый выход, Ctrl+R, обновление и диспетчер задач не считаются.",
            "**Neler sayılır:** ilk 75 saniye içinde bir çökme veya Windows'ta 30 saniye yanıt vermeyen pencere. İkisi de aynı Discord ve PhoeCord sürümünde, en çok 3 gün önce olmalı. Hemen çıkmak, Ctrl+R, güncelleme ve Görev Yöneticisi sayılmaz.",
          ],
          [
            "**What you choose then:** turn your plugins back on, keep them off and pick the ones you want, or never do this again. The choice is in Discord and on the window's **{gui-tab-install}** tab.",
            "**Что можно выбрать:** включить плагины снова, оставить выключенными и выбрать нужные или больше так не делать. Выбор есть и в Discord, и на вкладке **{gui-tab-install}** в окне.",
            "**Sonra ne seçersin:** eklentileri yeniden açmak, kapalı bırakıp istediklerini seçmek veya bunu bir daha yapmamak. Seçim Discord'da ve penceredeki **{gui-tab-install}** sekmesindedir.",
          ],
          [
            "**By hand:** `phoecord launch --channel phoenix --safe` starts one safe start. The **{phoenix-pc-safe-mode}** switch is on PhoeCord's page in Discord, in the window's settings and in `phoecord safe-mode on|off`.",
            "**Вручную:** `phoecord launch --channel phoenix --safe` делает один безопасный запуск. Переключатель **{phoenix-pc-safe-mode}** есть на странице PhoeCord в Discord, в настройках окна и в команде `phoecord safe-mode on|off`.",
            "**Elle:** `phoecord launch --channel phoenix --safe` bir kez güvenli başlatır. **{phoenix-pc-safe-mode}** anahtarı Discord'daki PhoeCord sayfasında, pencerenin ayarlarında ve `phoecord safe-mode on|off` komutundadır.",
          ],
          [
            "**Its limits:** it turns off plugins, not themes or PhoeCord's own parts. On Macs crashes are not seen, so there it works only by hand.",
            "**Границы:** выключаются плагины, а не темы и не части самого PhoeCord. На Mac сбои не видны, поэтому там режим работает только вручную.",
            "**Sınırları:** eklentileri kapatır, temaları veya PhoeCord'un kendi bölümlerini değil. Mac'te çökmeler görülmez, orada yalnızca elle çalışır.",
          ],
        ] },
        { p: [
          "Still crashing? [Discord does not start](/guides/discord-does-not-start).",
          "Всё равно падает? [Discord не запускается](/guides/discord-does-not-start).",
          "Hâlâ çöküyor mu? [Discord açılmıyor](/guides/discord-does-not-start).",
        ] },
      ],
    },
    {
      id: "gate-only",
      title: "{gui-settings-gate-only}",
      blocks: [
        { p: [
          "Discord Phoenix opens with PhoeCord's access-screen bypass only: no plugins, no pages, no proxy. PhoeCord does this by itself on a Discord build where it does not find what it needs, for example a very new Canary, so that Discord always opens. The next PhoeCord update usually brings the plugins back.",
          "Discord Phoenix открывается только с обходом экрана доступа: без плагинов, страниц и прокси. PhoeCord сам так делает на сборке Discord, где не находит нужного, например на совсем новой Canary, чтобы Discord всегда открывался. Плагины обычно возвращает следующее обновление PhoeCord.",
          "Discord Phoenix yalnızca PhoeCord'un erişim ekranını geçmesiyle açılır: eklenti, sayfa ve proxy yoktur. PhoeCord bunu, gerekeni bulamadığı bir Discord sürümünde, örneğin çok yeni bir Canary'de, Discord her zaman açılsın diye kendiliğinden yapar. Eklentileri genellikle bir sonraki PhoeCord güncellemesi geri getirir.",
        ] },
        { ul: [
          [
            "The setting on the window's **{gui-tab-settings}** tab: **{gui-settings-gate-only-auto}** (default), **{gui-settings-gate-only-on}** or **{gui-settings-gate-only-off}**.",
            "Настройка на вкладке **{gui-tab-settings}** в окне: **{gui-settings-gate-only-auto}** (по умолчанию), **{gui-settings-gate-only-on}** или **{gui-settings-gate-only-off}**.",
            "Penceredeki **{gui-tab-settings}** sekmesindeki ayar: **{gui-settings-gate-only-auto}** (varsayılan), **{gui-settings-gate-only-on}** veya **{gui-settings-gate-only-off}**.",
          ],
          [
            "For one start: `--gate-only`, or `--full` to try everything on an unknown build.",
            "На один запуск: `--gate-only` или `--full`, чтобы попробовать всё на незнакомой сборке.",
            "Tek bir başlatma için: `--gate-only` veya bilinmeyen bir sürümde her şeyi denemek için `--full`.",
          ],
        ] },
      ],
    },
    {
      id: "transport",
      title: ["Proxy or inside Discord", "Через прокси или внутри Discord", "Proxy üzerinden veya Discord'un içinde"],
      blocks: [
        { p: [
          "PhoeCord can reach Discord's traffic through its local proxy or from inside the program. It picks by itself and says which in the terminal. On today's 2.0.x builds it is always the proxy, because they receive answers as a stream that the other way does not read. To force one: **{phoenix-pc-transport}** on PhoeCord's page, `transport` under `[phoenix]`, or `--transport proxy|in-process` for one start.",
          "До трафика Discord PhoeCord добирается через локальный прокси или изнутри программы. Способ он выбирает сам и пишет о нём в терминале. На нынешних сборках 2.0.x это всегда прокси: ответы приходят потоком, который второй способ не читает. Выбрать самому: **{phoenix-pc-transport}** на странице PhoeCord, `transport` в `[phoenix]` или `--transport proxy|in-process` на один запуск.",
          "PhoeCord, Discord'un trafiğine yerel proxy'siyle veya programın içinden ulaşabilir. Kendisi seçer ve terminalde yazar. Bugünkü 2.0.x sürümlerinde bu hep proxy'dir, çünkü yanıtlar öteki yolun okumadığı bir akış olarak gelir. Birini zorlamak için: PhoeCord sayfasındaki **{phoenix-pc-transport}**, `[phoenix]` altındaki `transport` veya tek başlatma için `--transport proxy|in-process`.",
        ] },
      ],
    },
    {
      id: "other-mods",
      title: ["Another mod beside PhoeCord", "Другой мод рядом с PhoeCord", "PhoeCord'un yanında başka bir mod"],
      blocks: [
        { p: [
          "On Phoenix for Windows another mod's DLL can load after PhoeCord's: `--also-inject <DLL>` for one start (it can be repeated), or `also_inject` under `[phoenix]` in `config.toml`. If the file is missing, Discord is not started. PhoeCord is not tested together with other mods.",
          "В Phoenix для Windows после PhoeCord может загрузиться DLL другого мода: `--also-inject <DLL>` на один запуск (можно повторять) или `also_inject` в `[phoenix]` файла `config.toml`. Если файла нет, Discord не запустится. Вместе с другими модами PhoeCord не проверяется.",
          "Windows'taki Phoenix'te başka bir modun DLL dosyası PhoeCord'unkinden sonra yüklenebilir: tek başlatma için `--also-inject <DLL>` (tekrarlanabilir) veya `config.toml` içinde `[phoenix]` altındaki `also_inject`. Dosya yoksa Discord başlatılmaz. PhoeCord diğer modlarla birlikte denenmez.",
        ] },
      ],
    },
  ],
};
