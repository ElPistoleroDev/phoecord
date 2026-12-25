import { DC, DOCS, type TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "bypass",
  group: "use",
  title: ["Blocked networks (experimental)", "Сети с блокировкой (эксперимент)", "Engelli ağlar (deneysel)"],
  short: ["Blocked networks", "Сети с блокировкой", "Engelli ağlar"],
  lead: [
    "PhoeCord can look for a way to Discord on networks that block it. What it does, what the tab shows, and what it never touches.",
    "PhoeCord может искать путь к Discord в сетях, где он заблокирован. Что он делает, что показывает вкладка и чего он не трогает.",
    "PhoeCord, Discord'u engelleyen ağlarda bir yol arayabilir. Ne yaptığı, sekmenin ne gösterdiği ve neye dokunmadığı.",
  ],
  description: [
    "PhoeCord's experimental bypass for networks that block Discord: how it works with and without a driver, what each status means and how to remove it.",
    "Экспериментальный обход блокировок в PhoeCord для сетей без Discord: как он работает с драйвером и без, что значит каждый статус и как его убрать.",
    "PhoeCord'un Discord'u engelleyen ağlar için deneysel yolu: sürücülü ve sürücüsüz nasıl çalışır, durumlar ne demek ve nasıl kaldırılır.",
  ],
  sections: [
    {
      id: "bypass",
      title: ["What it does", "Что он делает", "Ne yapar"],
      blocks: [
        { p: [
          "On some networks Discord is blocked. PhoeCord 1.5.0 and later can look for a way through by itself. This is an **experimental** feature: it may not work on your network, and it can stop working when the network changes. It is off until you switch it on.",
          "В некоторых сетях Discord заблокирован. PhoeCord начиная с версии 1.5.0 умеет сам искать путь. Это **экспериментальная** функция: в вашей сети она может не сработать, а если в сети что-то поменяют, может перестать работать. Пока вы её не включите, она выключена.",
          "Discord bazı ağlarda engelli. PhoeCord 1.5.0 ve sonrası kendisi bir yol arayabilir. Bu **deneysel** bir özellik: senin ağında çalışmayabilir ve ağ değiştiğinde çalışmayı bırakabilir. Sen açana kadar kapalıdır.",
        ] },
        { p: [
          "PhoeCord checks sign-in, chat, and pictures and files, each on its own. If they answer, it changes nothing. If not, it tries one method after another, remembers what worked on this network and starts with it next time. Voice is checked when you join a call; the methods without a driver help voice only in Discord Phoenix on Windows. Only Discord's traffic is meant to be changed: other sites, games and Windows' own network settings stay as they are, and your traffic does not go through anybody else's servers. If the network gives false addresses for Discord, PhoeCord asks a public DNS service (Cloudflare, Google or AdGuard) for the right ones.",
          "PhoeCord отдельно проверяет вход, чат, а также картинки и файлы. Если они отвечают, он ничего не меняет. Если нет, пробует способы один за другим, запоминает, что сработало в этой сети, и в следующий раз начинает с этого. Голос проверяется, когда вы заходите в звонок; способы без драйвера помогают голосу только в Discord Phoenix на Windows. Меняться должен только трафик Discord: другие сайты, игры и сетевые настройки Windows остаются как были, и через чужие серверы ваш трафик не идёт. Если сеть выдаёт для Discord ложные адреса, PhoeCord спрашивает настоящие у публичного DNS (Cloudflare, Google или AdGuard).",
          "PhoeCord girişi, sohbeti, bir de resimleri ve dosyaları ayrı ayrı kontrol eder. Yanıt veriyorlarsa hiçbir şeyi değiştirmez. Vermiyorlarsa yöntemleri sırayla dener, bu ağda işe yarayanı hatırlar ve bir dahaki sefere onunla başlar. Ses, bir aramaya katıldığında kontrol edilir; sürücüsüz yöntemler sese yalnızca Windows'taki Discord Phoenix'te yardımcı olur. Yalnızca Discord trafiğinin değişmesi hedeflenir: diğer siteler, oyunlar ve Windows'un kendi ağ ayarları olduğu gibi kalır, trafiğin de başkasının sunucularından geçmez. Ağ, Discord için yanlış adres veriyorsa PhoeCord doğrusunu herkese açık bir DNS hizmetine (Cloudflare, Google veya AdGuard) sorar.",
        ] },
        { p: [
          "How to switch it on, step by step: [Discord is blocked](/guides/discord-blocked).",
          "Как включить, по шагам: [Discord заблокирован](/guides/discord-blocked).",
          "Nasıl açılır, adım adım: [Discord engelli](/guides/discord-blocked).",
        ] },
      ],
    },
    {
      id: "flow",
      title: ["Flow, the way with a driver (Windows)", "Flow, способ с драйвером (Windows)", "Flow, sürücülü yol (Windows)"],
      blocks: [
        { p: [
          "When the methods without a driver are not enough, press **Download Flow** on the same tab and then **Download and install**. Windows asks for administrator rights once, and **How far to go** changes to **All the way, with Flow**. This adds a service that PhoeCord starts only when it is needed, and WinDivert, a driver that can change network packets. An antivirus may object to WinDivert; if it blocks a file, PhoeCord goes on without Flow. And a game's anti-cheat may not accept it; PhoeCord can pause Flow while Valorant or FACEIT runs.",
          "Если способов без драйвера мало, нажмите на той же вкладке **Скачать Flow**, а затем **Скачать и установить**. Windows один раз спросит права администратора, а **Как далеко заходить** переключится на **До конца, с Flow**. Появятся служба, которую PhoeCord запускает только при необходимости, и WinDivert, драйвер, который умеет менять сетевые пакеты. Антивирус может ругаться на WinDivert; если он заблокирует файл, PhoeCord продолжит работать без Flow. А античит игры может его не принять; PhoeCord умеет останавливать Flow, пока запущен Valorant или FACEIT.",
          "Sürücüsüz yöntemler yetmezse aynı sekmede **Flow'u indir**, sonra **İndir ve kur** düğmesine bas. Windows bir kez yönetici izni ister ve **Ne kadar ileri gidilsin** ayarı **Sonuna kadar, Flow ile** olur. Bu, PhoeCord'un yalnızca gerektiğinde başlattığı bir hizmet ve ağ paketlerini değiştirebilen bir sürücü olan WinDivert'i ekler. Bir antivirüs WinDivert'e itiraz edebilir; bir dosyayı engellerse PhoeCord, Flow olmadan devam eder. Bir oyunun hile koruması da onu kabul etmeyebilir; PhoeCord, Valorant veya FACEIT çalışırken Flow'u duraklatabilir.",
        ] },
        { p: [
          "Flow is built on [Flowseal's zapret-discord-youtube](https://github.com/Flowseal/zapret-discord-youtube).",
          "Flow сделан на основе [zapret-discord-youtube от Flowseal](https://github.com/Flowseal/zapret-discord-youtube).",
          "Flow, [Flowseal'in zapret-discord-youtube](https://github.com/Flowseal/zapret-discord-youtube) projesi temel alınarak yapıldı.",
        ] },
      ],
    },
    {
      id: "bypass-status",
      title: ["What the status means", "Что значит статус", "Durum ne demek"],
      blocks: [
        { table: {
          head: [[
            "Status",
            "Состояние",
            "Durum",
          ], [
            "What it means",
            "Что это значит",
            "Ne anlama geliyor",
          ]],
          rows: [
            [[
              "Off",
              "Выключено",
              "Kapalı",
            ], [
              "Nothing runs and nothing is checked",
              "Ничего не запущено и ничего не проверяется",
              "Hiçbir şey çalışmıyor ve hiçbir şey kontrol edilmiyor",
            ]],
            [[
              "PhoeCord is not running",
              "PhoeCord не запущен",
              "PhoeCord çalışmıyor",
            ], [
              "Open Discord from the PhoeCord window. Right after you switch the bypass on, Discord has to be restarted once",
              "Откройте Discord из окна PhoeCord. Сразу после включения обхода Discord нужно один раз перезапустить",
              "Discord'u PhoeCord penceresinden aç. Engel aşmayı yeni açtıysan Discord'un bir kez yeniden başlatılması gerekir",
            ]],
            [[
              "Starting",
              "Запускается",
              "Başlatılıyor",
            ], [
              "PhoeCord is reading the new settings",
              "PhoeCord читает новые настройки",
              "PhoeCord yeni ayarları okuyor",
            ]],
            [[
              "Looking for what works",
              "Ищем рабочий способ",
              "Çalışan yöntem aranıyor",
            ], [
              "It is trying the methods one after another",
              "Он пробует способы один за другим",
              "Yöntemleri sırayla deniyor",
            ]],
            [[
              "Discord answers",
              "Discord отвечает",
              "Discord yanıt veriyor",
            ], [
              "Sign-in and chat work. The lines below it show each part and the method in use; \"direct connection\" means nothing had to be changed",
              "Вход и чат работают. Ниже видно каждую часть и способ, который сейчас используется; «прямое соединение» значит, что менять ничего не пришлось",
              "Giriş ve sohbet çalışıyor. Altındaki satırlar her parçayı ve kullanılan yöntemi gösterir; \"doğrudan bağlantı\" hiçbir şeyin değiştirilmesi gerekmediği anlamına gelir",
            ]],
            [[
              "Nothing worked on this network",
              "В этой сети ничего не сработало",
              "Bu ağda hiçbir şey işe yaramadı",
            ], [
              "Every allowed method failed. PhoeCord tries again by itself, less and less often",
              "Все разрешённые способы не помогли. PhoeCord пробует снова сам, всё реже и реже",
              "İzin verilen yöntemlerin hepsi başarısız oldu. PhoeCord giderek seyrekleşen aralıklarla kendisi yeniden dener",
            ]],
            [[
              "No internet, or Discord is down",
              "Нет интернета или Discord не работает",
              "İnternet yok veya Discord çökmüş",
            ], [
              "This does not look like a block. PhoeCord waits and checks again",
              "На блокировку не похоже. PhoeCord подождёт и проверит снова",
              "Bu bir engele benzemiyor. PhoeCord bekler ve yeniden kontrol eder",
            ]],
            [[
              "Another bypass tool is running",
              "Уже работает другая программа для обхода",
              "Başka bir engel aşma aracı çalışıyor",
            ], [
              "zapret, GoodbyeDPI or something similar is on. PhoeCord leaves it alone and does not start Flow",
              "Включён zapret, GoodbyeDPI или что-то похожее. PhoeCord эту программу не трогает и Flow не запускает",
              "zapret, GoodbyeDPI veya benzeri bir araç açık. PhoeCord ona dokunmaz ve Flow'u başlatmaz",
            ]],
            [[
              "Paused for a game",
              "Пауза на время игры",
              "Oyun için duraklatıldı",
            ], [
              "Flow is stopped until you close the game",
              "Flow остановлен, пока вы не закроете игру",
              "Flow, sen oyunu kapatana kadar durdurulur",
            ]],
            [[
              "Not used: you have a proxy of your own",
              "Не используется: у вас указан свой прокси",
              "Kullanılmıyor: kendi proxy'n var",
            ], [
              "Discord goes through the proxy (`upstream`) from Settings, so PhoeCord does not look for a way itself",
              "Discord идёт через прокси (`upstream`) из «Настроек», поэтому PhoeCord сам путь не ищет",
              "Discord, Ayarlar'daki proxy (`upstream`) üzerinden gidiyor, bu yüzden PhoeCord kendisi yol aramıyor",
            ]],
          ],
        } },
      ],
    },
    {
      id: "bypass-off",
      title: ["Switching it off", "Как выключить", "Kapatmak"],
      blocks: [
        { p: [
          "Turn the switch off: PhoeCord stops checking and changing anything. If you installed Flow, press **Remove** on the Flow card: the service, the driver and the `PhoeCord Flow` folder in Program Files are deleted. Uninstalling PhoeCord removes them too.",
          "Выключите переключатель: PhoeCord перестанет что-либо проверять и менять. Если вы ставили Flow, нажмите **Удалить** на карточке Flow: служба, драйвер и папка `PhoeCord Flow` в Program Files удалятся. При удалении PhoeCord они тоже удаляются.",
          "Seçeneği kapat: PhoeCord kontrol etmeyi ve değiştirmeyi bırakır. Flow'u kurduysan Flow kartında **Kaldır** düğmesine bas: hizmet, sürücü ve Program Files içindeki `PhoeCord Flow` klasörü silinir. PhoeCord'u kaldırmak bunları da siler.",
        ] },
        { p: [
          `Settings: [the bypass section](/wiki/config#config-bypass). For the curious: [how it is built](${DOCS}/BYPASS.md) (in English). It did not work? Tell us in [Discord](${DC}) and attach \`bypass-status.json\` from the [data folder](/wiki/files#folders).`,
          `Настройки: [раздел обхода](/wiki/config#config-bypass). Для любопытных: [как он устроен](${DOCS}/BYPASS.md) (на английском). Не сработало? Напишите в [Discord](${DC}) и приложите \`bypass-status.json\` из [папки данных](/wiki/files#folders).`,
          `Ayarlar: [engel aşma bölümü](/wiki/config#config-bypass). Merak edenler için: [nasıl yapıldı](${DOCS}/BYPASS.md) (İngilizce). İşe yaramadı mı? [Discord](${DC}) sunucumuzda yaz ve [veri klasöründeki](/wiki/files#folders) \`bypass-status.json\` dosyasını ekle.`,
        ] },
      ],
    },
  ],
};
