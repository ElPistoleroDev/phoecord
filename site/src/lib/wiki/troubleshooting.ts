import { DC, DOCS, type TPage } from "./types.ts";

const HEAD: [string, string, string][] = [["What you see", "Что видно", "Ne görüyorsun"], ["What to do", "Что делать", "Ne yapmalı"]];

export const PAGE: TPage = {
  slug: "troubleshooting",
  group: "reference",
  title: ["When something is wrong", "Если что-то не так", "Bir şey ters gidince"],
  short: ["Troubleshooting", "Решение проблем", "Sorun giderme"],
  lead: [
    "What you see and what helps, in short. For Discord that does not start at all there is a guide.",
    "Что вы видите и что помогает, коротко. Если Discord не запускается совсем, для этого есть инструкция.",
    "Ne gördüğün ve neyin işe yaradığı, kısaca. Discord hiç açılmıyorsa bunun için bir rehber var.",
  ],
  description: [
    "Fixes for common PhoeCord problems: no connection, certificate errors, plugins or themes that do nothing, updates that were refused, and missing sounds.",
    "Решения частых проблем с PhoeCord: нет соединения, ошибки сертификата, не работают плагины или темы, отклонённые обновления, пропавшие звуки.",
    "Sık PhoeCord sorunlarının çözümleri: bağlantı yok, sertifika hataları, çalışmayan eklentiler veya temalar, reddedilen güncellemeler, gelmeyen sesler.",
  ],
  sections: [
    {
      id: "troubleshooting",
      title: ["First", "Сначала", "Önce"],
      blocks: [
        { ul: [
          ["Close Discord completely, also in the tray, and open it with PhoeCord's shortcut.", "Полностью закройте Discord, в том числе в трее, и откройте его ярлыком PhoeCord.", "Discord'u sistem tepsisi dahil tamamen kapat ve PhoeCord'un kısayoluyla aç."],
          ["Update PhoeCord: many problems are already fixed in the newest version.", "Обновите PhoeCord: многое уже исправлено в новой версии.", "PhoeCord'u güncelle: çoğu sorun en yeni sürümde zaten düzeltilmiştir."],
          ["Does Discord not start, crash or stay on \"Starting\"? [Discord does not start](/guides/discord-does-not-start).", "Discord не запускается, падает или висит на «Starting»? [Discord не запускается](/guides/discord-does-not-start).", "Discord açılmıyor, çöküyor veya \"Starting\" ekranında mı kalıyor? [Discord açılmıyor](/guides/discord-does-not-start)."],
          [`Still stuck? [Collect the logs](/guides/collect-logs) and ask in our [Discord](${DC}).`, `Не помогло? [Соберите логи](/guides/collect-logs) и спросите в нашем [Discord](${DC}).`, `Hâlâ olmuyor mu? [Günlükleri topla](/guides/collect-logs) ve [Discord](${DC}) sunucumuzda sor.`],
        ] },
        { p: ["In a terminal:", "В терминале:", "Terminalde:"] },
        { code: [
          "phoecord selftest     # REST + Gateway against the real Discord, no login\nphoecord paths        # where config, CA and plugins are\nphoecord plugins      # which plugins are on\nPHOECORD_LOG=phoecord=debug phoecord run   # more logging",
          "phoecord selftest     # REST + Gateway на настоящем Discord, без входа\nphoecord paths        # где конфиг, CA и плагины\nphoecord plugins      # какие плагины включены\nPHOECORD_LOG=phoecord=debug phoecord run   # подробнее в лог",
          "phoecord selftest     # gerçek Discord'a karşı REST + Gateway, giriş gerekmez\nphoecord paths        # yapılandırma, CA ve eklentiler nerede\nphoecord plugins      # hangi eklentiler açık\nPHOECORD_LOG=phoecord=debug phoecord run   # daha ayrıntılı günlük",
        ] },
      ],
    },
    {
      id: "connection",
      title: ["Connection and certificate", "Соединение и сертификат", "Bağlantı ve sertifika"],
      blocks: [
        { table: { head: HEAD, rows: [
          [[
            "Discord shows \"connecting\" forever",
            "Discord вечно «подключается»",
            "Discord durmadan \"bağlanıyor\" gösteriyor",
          ], [
            "Is the proxy running? Is the port free (`listen`)? Start Discord with `phoecord launch`",
            "Работает ли прокси? Свободен ли порт (`listen`)? Запускайте через `phoecord launch`",
            "Proxy çalışıyor mu? Port boş mu (`listen`)? Discord'u `phoecord launch` ile başlat",
          ]],
          [[
            "Certificate / TLS errors",
            "Ошибки сертификата / TLS",
            "Sertifika / TLS hataları",
          ], [
            "`phoecord trust`, then restart Discord. Linux: install NSS `certutil`; Flatpak and Snap have their own NSS database",
            "`phoecord trust`, затем перезапустите Discord. Linux: поставьте NSS `certutil`; у Flatpak и Snap свои базы NSS",
            "`phoecord trust`, sonra Discord'u yeniden başlat. Linux: NSS `certutil` kur; Flatpak ve Snap'in kendi NSS veritabanı var",
          ]],
          [[
            "Works in the browser, not in the app",
            "В браузере работает, в приложении нет",
            "Tarayıcıda çalışıyor, uygulamada çalışmıyor",
          ], [
            "The app started without the proxy: quit it fully and use `phoecord launch`",
            "Приложение запущено без прокси: закройте его полностью и используйте `phoecord launch`",
            "Uygulama proxy olmadan başlamış: tamamen çık ve `phoecord launch` kullan",
          ]],
          [[
            "Port used by another program",
            "Порт занят другой программой",
            "Portu başka bir program kullanıyor",
          ], [
            "Change `listen` in `config.toml`",
            "Измените `listen` в `config.toml`",
            "`config.toml` dosyasında `listen` değerini değiştir",
          ]],
          [[
            "Loader cannot reach the proxy",
            "Загрузчик не достучался до прокси",
            "Yükleyici proxy'ye ulaşamıyor",
          ], [
            "`loader.log` shows `ipc: no proxy reachable`: the client started without `phoecord run`/`launch`. Harmless; start with `phoecord launch`",
            "`loader.log`: `ipc: no proxy reachable`: клиент запущен без `phoecord run`/`launch`. Это безвредно; запускайте через `phoecord launch`",
            "`loader.log` dosyasında `ipc: no proxy reachable` var: istemci `phoecord run`/`launch` olmadan başlamış. Zararsız; `phoecord launch` ile başlat",
          ]],
        ] } },
        { p: [
          "**Your own VPN or zapret.** PhoeCord connects by itself, outside a program that works per app. Give it that program's address as `upstream`: [config.toml](/wiki/config#config-general). `phoecord selftest` checks it. Or let PhoeCord look for a way: [Blocked networks](/wiki/bypass).",
          "**Свой VPN или zapret.** PhoeCord соединяется сам, мимо программы, которая работает по списку приложений. Укажите её адрес в `upstream`: [config.toml](/wiki/config#config-general). `phoecord selftest` это проверит. Или пусть PhoeCord сам поищет путь: [Сети с блокировкой](/wiki/bypass).",
          "**Kendi VPN'in veya zapret.** PhoeCord kendisi bağlanır, uygulama bazında çalışan bir programın dışında kalır. O programın adresini `upstream` olarak ver: [config.toml](/wiki/config#config-general). `phoecord selftest` bunu denetler. Ya da PhoeCord bir yol arasın: [Engelli ağlar](/wiki/bypass).",
        ] },
      ],
    },
    {
      id: "plugins-themes",
      title: ["Plugins and themes", "Плагины и темы", "Eklentiler ve temalar"],
      blocks: [
        { table: { head: HEAD, rows: [
          [[
            "Breaks after enabling a plugin",
            "Ломается после включения плагина",
            "Bir eklentiyi açınca bozuluyor",
          ], [
            "`phoecord disable <id>`, reproduce, attach the debug log to an issue",
            "`phoecord disable <id>`, воспроизведите, приложите отладочный лог к issue",
            "`phoecord disable <id>`, sorunu yeniden oluştur, ayrıntılı günlüğü bir issue'ya ekle",
          ]],
          [[
            "A Gateway plugin does nothing",
            "Плагин Gateway ничего не делает",
            "Bir Gateway eklentisi hiçbir şey yapmıyor",
          ], [
            "Restart Discord so it reconnects (Ctrl+R on Windows)",
            "Перезапустите Discord, чтобы он переподключился (Ctrl+R в Windows)",
            "Yeniden bağlanması için Discord'u yeniden başlat (Windows'ta Ctrl+R)",
          ]],
          [["A plugin with on-screen parts does nothing", "Плагин, который рисует на экране, ничего не делает", "Ekranda bir şey gösteren eklenti çalışmıyor"], ["Restart Discord if the card asks for it. Then look at the card: it says when a part does not work on your Discord build", "Перезапустите Discord, если об этом просит карточка. Потом посмотрите на неё: там написано, если на вашей сборке Discord часть плагина не работает", "Kart istiyorsa Discord'u yeniden başlat. Sonra karta bak: Discord sürümünde bir bölüm çalışmıyorsa orada yazar"]],
          [[
            "A new Discord build opens without plugins",
            "Новая сборка Discord открывается без плагинов",
            "Yeni bir Discord sürümü eklentisiz açılıyor",
          ], [
            "Expected when the build does not pass PhoeCord's check (a build newer than the supported Stable and Canary ones): it starts gate-only until PhoeCord is updated",
            "Так и задумано, когда сборка не проходит проверку PhoeCord (сборка новее поддерживаемых Stable и Canary): она запускается только с обходом, пока PhoeCord не обновится",
            "Sürüm PhoeCord'un kontrolünden geçmediyse (desteklenen Stable ve Canary sürümlerinden daha yeniyse) bu beklenen bir durum: PhoeCord güncellenene kadar gate-only başlar",
          ]],
          [[
            "Config change ignored",
            "Изменение конфига не применилось",
            "Yapılandırma değişikliği dikkate alınmıyor",
          ], [
            "`config not reloaded` in the log means a TOML error",
            "`config not reloaded` в логе значит ошибку в TOML",
            "Günlükteki `config not reloaded`, TOML hatası demektir",
          ]],
          [["A theme is on but nearly nothing changes", "Тема включена, но почти ничего не меняется", "Tema açık ama neredeyse hiçbir şey değişmiyor"], ["Discord's own colour theme covers it: choose Dark or Light in Discord's appearance settings", "Её закрывает цветная тема самого Discord: выберите в его настройках внешнего вида тёмную или светлую", "Discord'un kendi renk teması üstünü örtüyor: Discord'un görünüm ayarlarında Koyu veya Açık seç"]],
          [["Discord's Nitro colour theme turned grey", "Цветная тема Nitro стала серой", "Discord'un Nitro renk teması griye döndü"], ["ClientTheme with its default colour does that: switch it off", "Так делает ClientTheme с цветом по умолчанию: выключите его", "Bunu varsayılan rengiyle ClientTheme yapar: kapat"]],
          [["A rule of yours hid too much", "Ваше правило спрятало лишнее", "Kendi kuralın fazlasını gizledi"], "`phoecord theme quick-css off`"],
          [["A built-in theme did not change after an update", "Встроенная тема не изменилась после обновления", "Yerleşik tema güncellemeden sonra değişmedi"], ["You edited its file, so it was kept. Delete it and press **{phoenix-themes-load-missing}**", "Вы правили её файл, поэтому он сохранён. Удалите его и нажмите **{phoenix-themes-load-missing}**", "Dosyasını düzenlediğin için korundu. Sil ve **{phoenix-themes-load-missing}** düğmesine bas"]],
        ] } },
      ],
    },
    {
      id: "discord-problems",
      title: ["Discord itself", "Сам Discord", "Discord'un kendisi"],
      blocks: [
        { table: { head: HEAD, rows: [
          [[
            "Phoenix shows \"This app isn't available for your account\"",
            "Phoenix показывает «This app isn't available for your account»",
            "Phoenix \"This app isn't available for your account\" diyor",
          ], [
            "Phoenix started without PhoeCord: start it from the PhoeCord window or the **Discord Phoenix (PhoeCord)** shortcut",
            "Phoenix запущен без PhoeCord: запустите его из окна PhoeCord или ярлыком **Discord Phoenix (PhoeCord)**",
            "Phoenix, PhoeCord olmadan başlamış: PhoeCord penceresinden veya **Discord Phoenix (PhoeCord)** kısayoluyla başlat",
          ]],
          [[
            "Discord opens on a \"No Access\" screen",
            "Discord открывается с экраном «No Access»",
            "Discord \"No Access\" ekranıyla açılıyor",
          ], [
            "Update PhoeCord, then start Discord with the **Discord Phoenix (PhoeCord)** shortcut. Still there: [collect the logs](/guides/collect-logs) and send them",
            "Обновите PhoeCord и запускайте Discord ярлыком **Discord Phoenix (PhoeCord)**. Если осталось, [соберите логи](/guides/collect-logs) и пришлите их",
            "PhoeCord'u güncelle, sonra Discord'u **Discord Phoenix (PhoeCord)** kısayoluyla başlat. Hâlâ çıkıyorsa [günlükleri topla](/guides/collect-logs) ve gönder",
          ]],
          [[
            "No notification and no sound for new messages (Windows)",
            "На новые сообщения нет уведомления и звука (Windows)",
            "Yeni mesajlarda bildirim ve ses yok (Windows)",
          ], [
            "Fixed in 1.4.4 for accounts Discord has not let into Phoenix: update PhoeCord and restart Discord. Still missing: send the `message_alerts:` line of `loader.log`",
            "Исправлено в 1.4.4 для аккаунтов, которым Discord не открыл Phoenix: обновите PhoeCord и перезапустите Discord. Если не помогло, пришлите строку `message_alerts:` из `loader.log`",
            "Discord'un Phoenix'e almadığı hesaplar için 1.4.4'te düzeltildi: PhoeCord'u güncelle ve Discord'u yeniden başlat. Hâlâ yoksa `loader.log` dosyasının `message_alerts:` satırını gönder",
          ]],
          [[
            "The desktop shortcut comes back",
            "Ярлык на рабочем столе возвращается",
            "Masaüstü kısayolu geri geliyor",
          ], [
            "Turn off **Keep a shortcut on the desktop** in the PhoeCord window's Settings (Windows). Since 1.4.0 updates and Phoenix installs honour it; the Start menu shortcut stays",
            "Выключите **Держать ярлык на рабочем столе** в настройках окна PhoeCord (Windows). С 1.4.0 обновления и установка Phoenix это учитывают; ярлык в меню «Пуск» остаётся",
            "PhoeCord penceresindeki Ayarlar'da **Masaüstünde kısayol tut** seçeneğini kapat (Windows). 1.4.0'dan beri güncellemeler ve Phoenix kurulumları buna uyar; Başlat menüsündeki kısayol kalır",
          ]],
          [[
            "The app offers **Update to …**",
            "Приложение предлагает **Обновить до …**",
            "Uygulama **… sürümüne güncelle** öneriyor",
          ], [
            "A newer build of the release is out: press it, or just open Discord, which downloads it in the background",
            "Вышла сборка новее: нажмите или просто откройте Discord, он скачает её в фоне",
            "Bu sürüm kanalında daha yenisi çıkmış: düğmeye bas veya yalnızca Discord'u aç, onu arka planda indirir",
          ]],
          [[
            "Loader missing after a Discord update (Electron Discord, Windows)",
            "Загрузчик пропал после обновления Discord (Electron-Discord, Windows)",
            "Discord güncellemesinden sonra yükleyici yok (Electron Discord, Windows)",
          ], [
            "Discord moved to a new `app-x.y.z` folder. Start Discord with `phoecord launch`: it copies `version.dll` first. Quit Discord fully if the old DLL is locked",
            "Discord переехал в новую папку `app-x.y.z`. Запустите через `phoecord launch`: он сначала скопирует `version.dll`. Если старая DLL занята, полностью закройте Discord",
            "Discord yeni bir `app-x.y.z` klasörüne geçmiş. Discord'u `phoecord launch` ile başlat: önce `version.dll` dosyasını kopyalar. Eski DLL kilitliyse Discord'dan tamamen çık",
          ]],
          [[
            "\"belongs to another program\"",
            "«belongs to another program»",
            "Dosyanın başka bir programa ait olduğu yazıyor",
          ], [
            "Another tool put its own `version.dll` there. Remove or rename it, then `phoecord launch`. PhoeCord never overwrites a file it did not write",
            "Другая программа положила свой `version.dll`. Удалите или переименуйте его, затем `phoecord launch`. PhoeCord никогда не перезаписывает файл, который не писал сам",
            "Başka bir araç oraya kendi `version.dll` dosyasını koymuş. Onu kaldır veya yeniden adlandır, sonra `phoecord launch`. PhoeCord kendi yazmadığı bir dosyanın üzerine asla yazmaz",
          ]],
          [[
            "Phoenix: a click on a member-list row does nothing",
            "Phoenix: клик по участнику в списке ничего не делает",
            "Phoenix: üye listesindeki bir satıra tıklamak hiçbir şey yapmıyor",
          ], [
            "The client's own fault, it happens gate-only too: click the author of a message or open the DM",
            "Это ошибка самого клиента, так и при запуске только с обходом: кликните по автору сообщения или откройте ЛС",
            "İstemcinin kendi hatası, gate-only iken de oluyor: bir mesajın yazarına tıkla veya DM'yi aç",
          ]],
          [["Discord says the build has expired", "Discord пишет, что срок сборки истёк", "Discord sürümün süresinin dolduğunu söylüyor"], ["Update Discord Phoenix on the window's **{gui-tab-install}** tab: [Which Phoenix starts](/wiki/launch#phoenix-builds)", "Обновите Discord Phoenix на вкладке **{gui-tab-install}** в окне: [Какой Phoenix запускается](/wiki/launch#phoenix-builds)", "Discord Phoenix'i penceredeki **{gui-tab-install}** sekmesinden güncelle: [Hangi Phoenix başlar](/wiki/launch#phoenix-builds)"]],
        ] } },
      ],
    },
    {
      id: "install-problems",
      title: ["Installing and updating", "Установка и обновление", "Kurma ve güncelleme"],
      blocks: [
        { p: [
          `**Antivirus / SmartScreen.** Check the hash against \`SHA256SUMS\`. If it matches and Defender quarantines \`version.dll\`, it is a false positive: tell us the release and the detection name in [Discord](${DC}).`,
          `**Антивирус / SmartScreen.** Сверьте хэш с \`SHA256SUMS\`. Если он совпал, а Defender помещает \`version.dll\` в карантин, это ложное срабатывание: сообщите нам релиз и название детекта в [Discord](${DC}).`,
          `**Antivirüs / SmartScreen.** Dosyanın özetini (hash) \`SHA256SUMS\` ile karşılaştır. Aynıysa ve Defender \`version.dll\` dosyasını karantinaya alıyorsa bu yanlış bir alarmdır: sürümü ve algılanan adı [Discord](${DC}) üzerinden bize yaz.`,
        ] },
        { p: [
          "**Update refused.** Messages such as \"does not match its line in SHA256SUMS\" or \"does not verify with PhoeCord's key\" mean nothing was installed. Run `phoecord upgrade` again; if the signature message persists, report it privately at once.",
          "**Обновление отклонено.** Сообщения вроде «does not match its line in SHA256SUMS» или «does not verify with PhoeCord's key» означают, что ничего не установлено. Выполните `phoecord upgrade` ещё раз; если сообщение про подпись повторяется, сразу сообщите приватно.",
          "**Güncelleme reddedildi.** \"does not match its line in SHA256SUMS\" veya \"does not verify with PhoeCord's key\" gibi mesajlar hiçbir şeyin kurulmadığı anlamına gelir. `phoecord upgrade` komutunu yeniden çalıştır; imza mesajı devam ederse hemen özel olarak bildir.",
        ] },
        { table: { head: HEAD, rows: [
          [["An update is downloaded but not installed", "Обновление скачано, но не ставится", "Güncelleme indirildi ama kurulmuyor"], ["A Discord is still open. Close all of them and start Discord from PhoeCord's shortcut", "Какой-то Discord ещё открыт. Закройте все и запустите Discord ярлыком PhoeCord", "Bir Discord hâlâ açık. Hepsini kapat ve Discord'u PhoeCord'un kısayoluyla başlat"]],
          [["Linux: the update does not install", "Linux: обновление не ставится", "Linux: güncelleme kurulmuyor"], ["Open the PhoeCord window, it asks for your password", "Откройте окно PhoeCord, оно спросит пароль", "PhoeCord penceresini aç, parolanı sorar"]],
          [["Mac: PhoeCord cannot put the new version in place", "Mac: PhoeCord не может положить новую версию на место", "Mac: PhoeCord yeni sürümü yerine koyamıyor"], ["Your account may not write to Applications: install the new `.dmg` by hand", "У вашего аккаунта нет прав на «Программы»: поставьте новый `.dmg` вручную", "Hesabının Uygulamalar klasörüne yazma izni yok: yeni `.dmg` dosyasını elle kur"]],
          [["Setup says a file cannot be written (Windows)", "Установщик пишет, что не может записать файл (Windows)", "Kurulum bir dosyanın yazılamadığını söylüyor (Windows)"], ["PhoeCord is still running: close Discord and PhoeCord, then run the setup again", "PhoeCord ещё работает: закройте Discord и PhoeCord и запустите установщик снова", "PhoeCord hâlâ çalışıyor: Discord'u ve PhoeCord'u kapat, sonra kurulumu yeniden çalıştır"]],
        ] } },
        { p: [
          `The full list, for developers and in English: [RUNBOOK.md](${DOCS}/RUNBOOK.md).`,
          `Полный список, для разработчиков и на английском: [RUNBOOK.md](${DOCS}/RUNBOOK.md).`,
          `Tam liste, geliştiriciler için ve İngilizce: [RUNBOOK.md](${DOCS}/RUNBOOK.md).`,
        ] },
      ],
    },
  ],
};
