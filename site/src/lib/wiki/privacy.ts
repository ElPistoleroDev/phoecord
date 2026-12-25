import { REPO, type TPage } from "./types.ts";

const IP: [string, string, string] = ["Your IP address", "Ваш IP-адрес", "IP adresini"];

export const PAGE: TPage = {
  slug: "privacy",
  group: "inside",
  title: ["Privacy and security", "Приватность и безопасность", "Gizlilik ve güvenlik"],
  lead: [
    "What PhoeCord can see, what leaves your computer and where it goes, and how your account is protected.",
    "Что видит PhoeCord, что уходит с вашего компьютера и куда и как защищён ваш аккаунт.",
    "PhoeCord neyi görebilir, bilgisayarından ne çıkar ve nereye gider, hesabın nasıl korunur.",
  ],
  description: [
    "What PhoeCord sends over the network and to whom, which plugins contact other sites, the local certificate, your Discord token, and how to report a leak.",
    "Что и кому PhoeCord отправляет по сети, какие плагины обращаются к другим сайтам, локальный сертификат, токен Discord и как сообщить об утечке.",
    "PhoeCord ağ üzerinden neyi kime gönderir, hangi eklentiler başka sitelere bağlanır, yerel sertifika, Discord token'ın ve bir sızıntı nasıl bildirilir.",
  ],
  sections: [
    {
      id: "network",
      title: ["What goes over the network", "Что уходит в сеть", "Ağa ne çıkar"],
      blocks: [
        { p: [
          "PhoeCord has no telemetry, no account and no server of its own. It works on your computer, between you and Discord. Besides Discord it contacts only these:",
          "У PhoeCord нет телеметрии, аккаунта и своего сервера. Он работает на вашем компьютере, между вами и Discord. Кроме Discord он обращается только сюда:",
          "PhoeCord'un telemetrisi, hesabı ve kendi sunucusu yoktur. Bilgisayarında, seninle Discord arasında çalışır. Discord dışında yalnızca bunlara bağlanır:",
        ] },
        { table: {
          head: [["Where", "Куда", "Nereye"], ["When", "Когда", "Ne zaman"], ["What they learn", "Что там узнают", "Ne öğrenirler"]],
          rows: [
            ["GitHub", ["At most once an hour, to look for a new PhoeCord, and to download it. Also for the plugin catalog", "Не чаще раза в час, чтобы найти новый PhoeCord и скачать его. И для каталога плагинов", "En çok saatte bir, yeni PhoeCord aramak ve indirmek için. Eklenti kataloğu için de"], IP],
            [["GitHub, for [PhoeCord badges](/badge)", "GitHub, за [значками PhoeCord](/badge)", "GitHub, [PhoeCord rozetleri](/badge) için"], ["Once an hour while GlobalBadges is on. The whole list is downloaded; whose profile you open stays on your computer", "Раз в час, пока включён GlobalBadges. Скачивается весь список, а чей профиль вы открыли, остаётся на вашем компьютере", "GlobalBadges açıkken saatte bir. Tüm liste indirilir; kimin profilini açtığın bilgisayarında kalır"], IP],
            [["Discord's download servers", "Серверы загрузки Discord", "Discord'un indirme sunucuları"], ["For builds of Discord Phoenix that PhoeCord keeps", "За сборками Discord Phoenix, которые держит PhoeCord", "PhoeCord'un tuttuğu Discord Phoenix sürümleri için"], IP],
            [["The site a theme or icon pack came from", "Сайт, откуда взята тема или набор иконок", "Temanın veya simge paketinin geldiği site"], ["When you install it, and when you let it update", "Когда вы их ставите и когда разрешили обновляться", "Kurduğunda ve güncellenmesine izin verdiğinde"], IP],
            [["The picture host of a theme", "Сайт с картинкой темы", "Temanın resminin olduğu site"], ["Only with themes whose picture is a link, such as ClearVision and Discord+", "Только у тем, где картинка по ссылке, например ClearVision и Discord+", "Yalnızca resmi bağlantı olan temalarda, örneğin ClearVision ve Discord+"], IP],
            [["Cloudflare, Google or AdGuard DNS", "DNS от Cloudflare, Google или AdGuard", "Cloudflare, Google veya AdGuard DNS"], ["Only with the bypass on, when your network gives false addresses for Discord", "Только с включённым обходом, если сеть выдаёт для Discord ложные адреса", "Yalnızca engel aşma açıkken, ağın Discord için yanlış adres verdiğinde"], ["That somebody at your address looks for Discord", "Что с вашего адреса ищут Discord", "Adresinden birinin Discord'u aradığını"]],
            [["The sites of some plugins", "Сайты некоторых плагинов", "Bazı eklentilerin siteleri"], ["Only while that plugin is on", "Только пока плагин включён", "Yalnızca o eklenti açıkken"], ["See the next table", "См. следующую таблицу", "Sonraki tabloya bak"]],
          ],
        } },
      ],
    },
    {
      id: "plugin-sites",
      title: ["Plugins that contact other sites", "Плагины, которые обращаются к другим сайтам", "Başka sitelere bağlanan eklentiler"],
      blocks: [
        { p: [
          "All of them are off until you switch them on. The site also sees your IP address. None of them gets your Discord token.",
          "Все они выключены, пока вы их не включите. Сайт видит и ваш IP-адрес. Токен Discord не получает никто.",
          "Hepsi sen açana kadar kapalıdır. Site IP adresini de görür. Hiçbiri Discord token'ını almaz.",
        ] },
        { table: {
          head: [["Plugin", "Плагин", "Eklenti"], ["Site", "Сайт", "Site"], ["What it is asked", "О чём спрашивают", "Ne sorulur"]],
          rows: [
            ["[Translate](/plugins/Translate)", "Google", ["The text you translate", "Текст, который вы переводите", "Çevirdiğin metin"]],
            ["[TimezoneDB](/plugins/TimezoneDB)", "`timezonedb.catvibers.me`", ["The user IDs of message authors and of people you look at", "ID авторов сообщений и людей, которых вы смотрите", "Mesaj yazarlarının ve baktığın kişilerin kullanıcı kimlikleri"]],
            ["[ReviewDB](/plugins/ReviewDB)", "`manti.vendicated.dev`", ["The user ID of everybody whose profile you open", "ID каждого, чей профиль вы открываете", "Profilini açtığın herkesin kullanıcı kimliği"]],
            ["[Decor](/plugins/Decor)", "`decor.fieryflames.dev`", ["The user IDs of people you see", "ID людей, которых вы видите", "Gördüğün kişilerin kullanıcı kimlikleri"]],
            ["[USRBG](/plugins/USRBG)", "`usrbg.is-hardly.online`", ["The whole list of banners, and the pictures you see", "Весь список баннеров и картинки, которые вы видите", "Afişlerin tüm listesi ve gördüğün resimler"]],
            ["[GlobalBadges](/plugins/GlobalBadges)", "`badges.equicord.org`", ["The whole list of badges, only with badges of other mods switched on", "Весь список значков, только если включены значки других модов", "Rozetlerin tüm listesi, yalnızca diğer modların rozetleri açıksa"]],
            ["[Dearrow](/plugins/Dearrow)", "`sponsor.ajay.app`", ["The IDs of YouTube videos in the messages you receive", "ID видео YouTube из сообщений, которые вам приходят", "Aldığın mesajlardaki YouTube videolarının kimlikleri"]],
            ["[GifProviderSwitcher](/plugins/GifProviderSwitcher)", "Tenor, Giphy", ["What you search for in the GIF picker", "Что вы ищете среди GIF", "GIF seçicide aradıkların"]],
            ["[MusicRichPresence](/plugins/MusicRichPresence)", "Last.fm, ListenBrainz", ["What the user name you wrote is listening to", "Что слушает указанный вами пользователь", "Yazdığın kullanıcı adının ne dinlediği"]],
            ["[SpotifyControls](/plugins/SpotifyControls)", "Spotify", ["Your clicks on the player's buttons", "Ваши нажатия на кнопки плеера", "Oynatıcı düğmelerine tıklamaların"]],
            ["[FixEmbeds](/plugins/FixEmbeds)", ["mirrors of X, Instagram and TikTok", "зеркала X, Instagram и TikTok", "X, Instagram ve TikTok aynaları"], ["The links you receive, only with the preview setting for other people's links on (since 1.6.0)", "Ссылки, которые вам прислали, только если включены превью чужих ссылок (с 1.6.0)", "Aldığın bağlantılar, yalnızca başkalarının bağlantıları için önizleme ayarı açıksa (1.6.0'dan beri)"]],
            ["[petpet](/plugins/petpet), [oneko](/plugins/oneko)", "GitHub", ["Their pictures", "Их картинки", "Resimleri"]],
          ],
        } },
        { p: [
          "Plugins other people wrote name the sites they contact before you install them.",
          "Плагины других людей перед установкой называют сайты, к которым обращаются.",
          "Başkalarının yazdığı eklentiler, kurmadan önce bağlandıkları siteleri söyler.",
        ] },
      ],
    },
    {
      id: "stored",
      title: ["What stays on your computer", "Что хранится на вашем компьютере", "Bilgisayarında ne kalır"],
      blocks: [
        { ul: [
          [
            "**Messages:** MessageLogger keeps deleted and edited messages in memory, and on disk only if you switch that on. ExportMessages writes a file when you ask.",
            "**Сообщения:** MessageLogger держит удалённые и изменённые сообщения в памяти, а на диске только если вы это включите. ExportMessages пишет файл, когда вы попросите.",
            "**Mesajlar:** MessageLogger silinen ve düzenlenen mesajları bellekte, yalnızca sen açarsan diskte tutar. ExportMessages sen isteyince dosya yazar.",
          ],
          [
            "**Sound:** VoiceTimeMachine keeps the last seconds of a call in memory and writes them only when you save.",
            "**Звук:** VoiceTimeMachine держит последние секунды звонка в памяти и записывает их, только когда вы сохраняете.",
            "**Ses:** VoiceTimeMachine aramanın son saniyelerini bellekte tutar ve yalnızca sen kaydedince yazar.",
          ],
          [
            "**Logs** have no token in them. The zip from **{gui-logs-collect}** also hides cookies, e-mails and IDs. Look through it before you give it to anybody.",
            "**В логах** нет токена. Zip от **{gui-logs-collect}** скрывает и cookie, почту и ID. Просмотрите его, прежде чем кому-то отдавать.",
            "**Günlüklerde** token yoktur. **{gui-logs-collect}** düğmesinin zip'i çerezleri, e-postaları ve kimlikleri de gizler. Birine vermeden önce göz at.",
          ],
          ["**Everything else:** [Files and logs](/wiki/files).", "**Всё остальное:** [Файлы и логи](/wiki/files).", "**Gerisi:** [Dosyalar ve günlükler](/wiki/files)."],
        ] },
      ],
    },
    {
      id: "security",
      title: ["How it is protected", "Как это защищено", "Nasıl korunur"],
      blocks: [
        { table: {
          head: ["", ""],
          rows: [
            [[
              "**Local CA**",
              "**Локальный CA**",
              "**Yerel CA**",
            ], [
              "Created on your computer on first run; unique to each install; never sent anywhere; 10-year life; limited by an X.509 name constraint to `discord.com`, `discordapp.com`, `discord.gg` and subdomains. `ca.key` is readable by its owner only",
              "Создаётся на вашем компьютере при первом запуске; уникален для каждой установки; никуда не отправляется; срок жизни 10 лет; ограничением имён X.509 привязан к `discord.com`, `discordapp.com`, `discord.gg` и поддоменам. `ca.key` читается только владельцем",
              "İlk çalıştırmada bilgisayarında oluşturulur; her kurulumda farklıdır; hiçbir yere gönderilmez; ömrü 10 yıl; X.509 ad kısıtlaması sayesinde yalnızca `discord.com`, `discordapp.com`, `discord.gg` ve alt alan adlarında geçerlidir. `ca.key` dosyasını yalnızca sahibi okuyabilir",
            ]],
            [[
              "**Proxy**",
              "**Прокси**",
              "**Proxy**",
            ], [
              "Accepts `127.0.0.1` only. Decrypts only Discord's API and Gateway",
              "Принимает только `127.0.0.1`. Расшифровывает только API и Gateway Discord",
              "Yalnızca `127.0.0.1` adresini kabul eder. Yalnızca Discord'un API ve Gateway trafiğinin şifresini çözer",
            ]],
            [[
              "**Your session**",
              "**Ваша сессия**",
              "**Oturumun**",
            ], [
              "The `Authorization` header is held in memory only, never written, never given to plugins; dropped after 30 minutes idle or on a 401. Calls go only to the Discord API host your client uses",
              "Заголовок `Authorization` хранится только в памяти, не записывается и не передаётся плагинам; сбрасывается через 30 минут простоя или при 401. Вызовы идут только на хост API Discord, который использует ваш клиент",
              "`Authorization` başlığı yalnızca bellekte tutulur, hiçbir yere yazılmaz, eklentilere verilmez; 30 dakika trafik olmazsa veya 401 yanıtında silinir. Çağrılar yalnızca istemcinin kullandığı Discord API sunucusuna gider",
            ]],
            [[
              "**IPC pipe**",
              "**IPC-канал**",
              "**IPC kanalı**",
            ], [
              `The Windows named pipe \`\\\\.\\pipe\\phoecord-<SID>\` accepts only your user, only from this computer; through it the loader reads and sets \`[loader]\` keys, clicks plugins' menu entries and windows, and reads what plugins show on screen (profiles, member counts, MessageLogger's marks). It cannot read your token. Details: [SECURITY.md](${REPO}/blob/main/SECURITY.md)`,
              `Именованный канал Windows \`\\\\.\\pipe\\phoecord-<SID>\` принимает только вашего пользователя и только с этого компьютера; через него загрузчик читает и меняет ключи \`[loader]\`, нажимает пункты меню и кнопки в окнах плагинов и читает то, что плагины показывают на экране (профили, число участников, отметки MessageLogger). Прочитать токен через него нельзя. Подробнее: [SECURITY.md](${REPO}/blob/main/SECURITY.md)`,
              `Windows'taki \`\\\\.\\pipe\\phoecord-<SID>\` adlı kanal yalnızca senin kullanıcını ve yalnızca bu bilgisayardan kabul eder. Yükleyici bu kanal üzerinden \`[loader]\` anahtarlarını okur ve ayarlar, eklentilerin menü girdilerine ve pencerelerine tıklar, eklentilerin ekranda gösterdiklerini okur (profiller, üye sayıları, MessageLogger'ın işaretleri). Token'ını okuyamaz. Ayrıntılar: [SECURITY.md](${REPO}/blob/main/SECURITY.md)`,
            ]],
            [[
              "**WASM plugins**",
              "**WASM-плагины**",
              "**WASM eklentileri**",
            ], [
              "No files, no network, no process; only the `rights` in `plugin.toml` (none by default); 50 ms soft / 1 s hard time limit per event and 32 MiB of memory",
              "Без файлов, сети и процесса; только права (`rights`) из `plugin.toml` (по умолчанию никаких); лимит времени на событие 50 мс мягкий / 1 с жёсткий и 32 МиБ памяти",
              "Dosya, ağ, süreç yok; yalnızca `plugin.toml` içindeki `rights` (varsayılan olarak hiçbiri); olay başına 50 ms yumuşak / 1 sn kesin süre sınırı ve 32 MiB bellek",
            ]],
            [[
              "**Updates**",
              "**Обновления**",
              "**Güncellemeler**",
            ], [
              "Only published releases, only when `SHA256SUMS` is signed with PhoeCord's offline minisign key for that exact version and the installer's SHA-256 matches. CI never sees the key",
              "Только опубликованные релизы, только если `SHA256SUMS` подписан офлайн-ключом minisign PhoeCord для именно этой версии и SHA-256 установщика совпадает. CI ключа не видит",
              "Yalnızca yayımlanmış sürümler; yalnızca `SHA256SUMS` tam o sürüm için PhoeCord'un çevrimdışı minisign anahtarıyla imzalanmışsa ve kurulum dosyasının SHA-256 değeri eşleşiyorsa. CI anahtarı hiç görmez",
            ]],
            [[
              "**Telemetry**",
              "**Телеметрия**",
              "**Telemetri**",
            ], [
              "None",
              "Нет",
              "Yok",
            ]],
          ],
        } },
        { p: [
          `Remove the CA with \`phoecord untrust\`, then delete the data folder. A leaked \`ca.key\` only ever endangered Discord's domains. More: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (it includes the security audit).`,
          `Убрать CA: \`phoecord untrust\`, затем удалить папку данных. Утёкший \`ca.key\` угрожал бы только доменам Discord. Подробнее: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (там же аудит безопасности).`,
          `CA'yı \`phoecord untrust\` ile kaldır, sonra veri klasörünü sil. Sızan bir \`ca.key\` yalnızca Discord'un alan adlarını tehlikeye atar. Daha fazlası: [SECURITY.md](${REPO}/blob/main/SECURITY.md) (güvenlik denetimi de içinde).`,
        ] },
        { note: [
          "Found a vulnerability or a leak? Report it privately by DM to `nandak070` on Discord, never in a public issue.",
          "Нашли уязвимость или утечку? Сообщите приватно личным сообщением `nandak070` в Discord, не в публичном issue.",
          "Bir güvenlik açığı veya sızıntı mı buldun? Herkese açık bir issue açma, Discord'da `nandak070` hesabına DM atarak özel olarak bildir.",
        ] },
      ],
    },
  ],
};
