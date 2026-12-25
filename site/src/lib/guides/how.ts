// The guides about PhoeCord itself: installing, updating, removing, moving, themes, and what to do when
// Discord does not start. Written with the three languages side by side, `[en, ru, tr]`, like the wiki.
import { t, LANGS, type Lang } from "../../i18n.ts";
import type { Guide } from "./types.ts";

type T = string | [en: string, ru: string, tr: string];
type InThree<X> = X extends string ? T : X extends (infer I)[] ? InThree<I>[] : X extends object ? { [K in keyof X]: InThree<X[K]> } : X;

const DC = "https://discord.gg/dV3pVd2aDY";
const RELEASES = "https://github.com/Nanda070/phoecord/releases";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

const CLOSE_ALL: T = [
  "Close Discord completely, also in the tray.",
  "Полностью закройте Discord, в том числе в трее.",
  "Discord'u sistem tepsisi dahil tamamen kapat.",
];
const OPEN: T = [
  `Open Discord with the ${SHORTCUT} shortcut.`,
  `Откройте Discord ярлыком ${SHORTCUT}.`,
  `Discord'u ${SHORTCUT} kısayoluyla aç.`,
];

const HOW: InThree<Guide>[] = [
  {
    slug: "install-phoecord",
    title: ["How to install PhoeCord", "Как установить PhoeCord", "PhoeCord nasıl kurulur?"],
    description: [
      "Install PhoeCord on Windows step by step: which file to take, what the Windows warning means, how to check the download, and where Linux and Mac differ.",
      "Установка PhoeCord на Windows по шагам: какой файл взять, что значит предупреждение Windows, как проверить загрузку и чем отличаются Linux и Mac.",
      "PhoeCord'u Windows'a adım adım kur: hangi dosya, Windows uyarısı ne demek, indirme nasıl denetlenir ve Linux ile Mac'te ne farklı.",
    ],
    lead: [
      "From the download to Discord with plugins, on Windows. Linux and Mac have pages of their own.",
      "От загрузки до Discord с плагинами на Windows. Для Linux и Mac есть отдельные страницы.",
      "İndirmeden eklentili Discord'a kadar, Windows için. Linux ve Mac'in kendi sayfaları var.",
    ],
    sections: [
      {
        title: ["Which file", "Какой файл", "Hangi dosya"],
        blocks: [
          { p: [
            "The [Download](/download) page offers the right one for your system.",
            "Страница [Скачать](/download) сама предложит подходящий для вашей системы.",
            "[İndir](/download) sayfası sistemine uygun olanı sunar.",
          ] },
          { table: {
            head: [["System", "Система", "Sistem"], ["File", "Файл", "Dosya"], ["Steps", "Шаги", "Adımlar"]],
            rows: [
              [["Windows 10 and 11 (x64)", "Windows 10 и 11 (x64)", "Windows 10 ve 11 (x64)"], "`PhoeCord_…_x64-setup.exe`", ["Below", "Ниже", "Aşağıda"]],
              [["Debian, Ubuntu, Mint", "Debian, Ubuntu, Mint", "Debian, Ubuntu, Mint"], "`PhoeCord_…_amd64.deb`", ["[Linux](/guides/discord-phoenix-linux)", "[Linux](/guides/discord-phoenix-linux)", "[Linux](/guides/discord-phoenix-linux)"]],
              [["Fedora, openSUSE", "Fedora, openSUSE", "Fedora, openSUSE"], "`PhoeCord_…_x86_64.rpm`", ["[Linux](/guides/discord-phoenix-linux)", "[Linux](/guides/discord-phoenix-linux)", "[Linux](/guides/discord-phoenix-linux)"]],
              [["Mac with Apple Silicon, macOS 13 or later", "Mac на Apple Silicon, macOS 13 или новее", "Apple Silicon'lu Mac, macOS 13 veya üstü"], "`PhoeCord_…_aarch64.dmg`", ["[Mac](/guides/discord-phoenix-mac)", "[Mac](/guides/discord-phoenix-mac)", "[Mac](/guides/discord-phoenix-mac)"]],
              [["Intel Mac", "Mac на Intel", "Intel işlemcili Mac"], ["No ready file", "Готового файла нет", "Hazır dosya yok"], ["[Building from source](/wiki/development#build)", "[Сборка из исходников](/wiki/development#build)", "[Kaynak koddan derleme](/wiki/development#build)"]],
            ],
          } },
          { p: [
            "The `phoecord-…` archives are the command line tool without a window.",
            "Архивы `phoecord-…` это консольная программа без окна.",
            "`phoecord-…` arşivleri penceresi olmayan komut satırı aracıdır.",
          ] },
        ],
      },
      {
        title: ["Install it on Windows", "Установка на Windows", "Windows'a kurulum"],
        howto: true,
        blocks: [
          { ol: [
            ["[Download](/download) the setup file and run it.", "[Скачайте](/download) установщик и запустите его.", "Kurulum dosyasını [indir](/download) ve çalıştır."],
            ["Windows says \"Windows protected your PC\"? Press **More info**, then **Run anyway**.", "Windows пишет «Система Windows защитила ваш компьютер»? Нажмите **Подробнее**, затем **Выполнить в любом случае**.", "Windows \"Windows bilgisayarınızı korudu\" mu diyor? **Ek bilgi**, sonra **Yine de çalıştır** düğmesine bas."],
            ["Open PhoeCord. On the **{gui-tab-install}** tab press **{gui-install-action}** and confirm the certificate when Windows asks.", "Откройте PhoeCord. На вкладке **{gui-tab-install}** нажмите **{gui-install-action}** и подтвердите сертификат, когда спросит Windows.", "PhoeCord'u aç. **{gui-tab-install}** sekmesinde **{gui-install-action}** düğmesine bas ve Windows sorunca sertifikayı onayla."],
            ["No Discord Phoenix on this PC? Press **{gui-phoenix-install-action|Stable}** on the same tab. More: [getting Discord Phoenix](/guides/get-discord-phoenix).", "На компьютере нет Discord Phoenix? На той же вкладке нажмите **{gui-phoenix-install-action|Stable}**. Подробнее: [как получить Discord Phoenix](/guides/get-discord-phoenix).", "Bu bilgisayarda Discord Phoenix yok mu? Aynı sekmede **{gui-phoenix-install-action|Stable}** düğmesine bas. Daha fazlası: [Discord Phoenix'i kurmak](/guides/get-discord-phoenix)."],
            CLOSE_ALL,
            [`Open it with the ${SHORTCUT} shortcut, from now on always. Discord's own shortcut starts it without PhoeCord.`, `Откройте его ярлыком ${SHORTCUT} и дальше открывайте только так. Собственный ярлык Discord запускает его без PhoeCord.`, `Onu ${SHORTCUT} kısayoluyla aç, bundan sonra hep böyle. Discord'un kendi kısayolu onu PhoeCord olmadan başlatır.`],
            ["In Discord's settings, at the end of the list on the left, open **{phoenix-sidebar-plugins}** and switch on what you like.", "В настройках Discord, в конце списка слева, откройте **{phoenix-sidebar-plugins}** и включите, что нравится.", "Discord ayarlarında, soldaki listenin sonunda **{phoenix-sidebar-plugins}** sayfasını aç ve beğendiklerini aç."],
          ] },
        ],
      },
      {
        title: ["Check the file first", "Сначала проверьте файл", "Önce dosyayı denetle"],
        blocks: [
          { p: [
            `The warning comes because the file has no paid publisher certificate. To be sure that it is ours, compare its hash with the line in \`SHA256SUMS\` from the same [release](${RELEASES}):`,
            `Предупреждение появляется, потому что у файла нет платного сертификата издателя. Чтобы убедиться, что файл наш, сравните его хеш со строкой в \`SHA256SUMS\` из того же [релиза](${RELEASES}):`,
            `Uyarı, dosyanın ücretli bir yayıncı sertifikası olmadığı için çıkar. Dosyanın bizim olduğundan emin olmak için özetini aynı [sürümdeki](${RELEASES}) \`SHA256SUMS\` satırıyla karşılaştır:`,
          ] },
          { code: "# Windows (PowerShell)\nGet-FileHash .\\<file> -Algorithm SHA256\n# macOS\nshasum -a 256 <file>\n# Linux\nsha256sum -c SHA256SUMS --ignore-missing" },
          { p: [
            "`SHA256SUMS` is signed too: `minisign -Vm SHA256SUMS -p update-key-2.pub`. The key is in [the repository](https://github.com/Nanda070/phoecord/tree/main/crates/phoecord-installer).",
            "`SHA256SUMS` тоже подписан: `minisign -Vm SHA256SUMS -p update-key-2.pub`. Ключ лежит [в репозитории](https://github.com/Nanda070/phoecord/tree/main/crates/phoecord-installer).",
            "`SHA256SUMS` de imzalıdır: `minisign -Vm SHA256SUMS -p update-key-2.pub`. Anahtar [depodadır](https://github.com/Nanda070/phoecord/tree/main/crates/phoecord-installer).",
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["Can I use PhoeCord without installing it?", "Можно ли пользоваться PhoeCord без установки?", "PhoeCord'u kurmadan kullanabilir miyim?"],
        a: [
          "On Windows, yes: [PhoeCord Portable](/download#portable) is one folder with everything in it. Only the local certificate is kept outside.",
          "На Windows да: [PhoeCord Portable](/download#portable) это одна папка, где есть всё. Вне её остаётся только локальный сертификат.",
          "Windows'ta evet: [PhoeCord Portable](/download#portable) her şeyi içeren tek bir klasördür. Yalnızca yerel sertifika dışında kalır.",
        ],
      },
      {
        q: ["Why does it need a certificate?", "Зачем ему сертификат?", "Neden sertifika gerekiyor?"],
        a: [
          "So that PhoeCord can read Discord's own traffic on your computer. It is made on your PC, never leaves it and works for Discord's addresses only: [privacy and security](/wiki/privacy#security).",
          "Чтобы PhoeCord мог читать трафик самого Discord на вашем компьютере. Он создаётся у вас, никуда не уходит и действует только для адресов Discord: [приватность и безопасность](/wiki/privacy#security).",
          "PhoeCord'un bilgisayarında Discord'un kendi trafiğini okuyabilmesi için. Bilgisayarında oluşturulur, oradan hiç çıkmaz ve yalnızca Discord'un adreslerinde geçerlidir: [gizlilik ve güvenlik](/wiki/privacy#security).",
        ],
      },
    ],
  },
  {
    slug: "themes-and-quick-css",
    title: ["Themes and your own CSS in Phoenix", "Темы и свой CSS в Discord Phoenix", "Phoenix'te temalar ve kendi CSS'in"],
    description: [
      "Change how Discord Phoenix looks: pick a theme, install one from a link, switch by time of day, add icon packs and write your own rules with Quick CSS.",
      "Как изменить вид Discord Phoenix: выбрать тему, поставить по ссылке, менять её по времени суток, добавить набор иконок и писать свои правила.",
      "Discord Phoenix'in görünümünü değiştir: tema seç, bağlantıdan kur, günün saatine göre değiştir, simge paketi ekle ve hızlı CSS ile kural yaz.",
    ],
    lead: [
      "Everything is on one page in Discord's settings: PhoeCord's section, Themes.",
      "Всё находится на одной странице в настройках Discord: раздел PhoeCord, темы.",
      "Hepsi Discord ayarlarında tek bir sayfada: PhoeCord bölümü, temalar.",
    ],
    sections: [
      {
        title: ["Pick a theme", "Выбрать тему", "Tema seç"],
        howto: true,
        blocks: [
          { ol: [
            ["In **Settings → Appearance** set Discord to Dark or Light. A Nitro colour theme paints over PhoeCord's.", "В настройках внешнего вида Discord выберите тёмную или светлую тему. Цветная тема Nitro закрывает темы PhoeCord.", "Discord'un görünüm ayarlarında Koyu veya Açık seç. Nitro renk teması PhoeCord'unkilerin üstünü örter."],
            ["In the same settings, at the end of the list on the left, open **{phoenix-sidebar-themes}**.", "В тех же настройках, в конце списка слева, откройте **{phoenix-sidebar-themes}**.", "Aynı ayarlarda, soldaki listenin sonunda **{phoenix-sidebar-themes}** sayfasını aç."],
            ["Click a theme. It is on at once, without a restart.", "Нажмите на тему. Она включится сразу, без перезапуска.", "Bir temaya tıkla. Yeniden başlatmadan hemen açılır."],
          ] },
          { p: ["What each built-in theme looks like: [the list](/wiki/themes#built-in).", "Как выглядит каждая встроенная тема: [список](/wiki/themes#built-in).", "Her yerleşik temanın nasıl göründüğü: [liste](/wiki/themes#built-in)."] },
        ],
      },
      {
        title: ["Install one from a link (since 1.6.0)", "Поставить по ссылке (с 1.6.0)", "Bağlantıdan kur (1.6.0'dan beri)"],
        blocks: [
          { ol: [
            ["Copy the `https` link to a theme file: `.toml` for PhoeCord, `.css` for Vencord and BetterDiscord. A page of the file on GitHub works too.", "Скопируйте ссылку `https` на файл темы: `.toml` для PhoeCord, `.css` для Vencord и BetterDiscord. Подойдёт и страница файла на GitHub.", "Tema dosyasının `https` bağlantısını kopyala: PhoeCord için `.toml`, Vencord ve BetterDiscord için `.css`. Dosyanın GitHub sayfası da olur."],
            ["Paste it under **{phoenix-themes-link-title}** and press **{phoenix-themes-link-look}**.", "Вставьте её в **{phoenix-themes-link-title}** и нажмите **{phoenix-themes-link-look}**.", "**{phoenix-themes-link-title}** altına yapıştır ve **{phoenix-themes-link-look}** düğmesine bas."],
            ["Read what does not carry over, press **{phoenix-themes-link-yes}** and click the theme in the list.", "Прочитайте, что не перенесётся, нажмите **{phoenix-themes-link-yes}** и выберите тему в списке.", "Nelerin aktarılamadığını oku, **{phoenix-themes-link-yes}** düğmesine bas ve listede temaya tıkla."],
          ] },
          { p: [
            "From a CSS theme only the colours come over. A `.css` file on your computer goes in with **{phoenix-themes-import}**.",
            "Из темы CSS переходят только цвета. Файл `.css` с вашего компьютера добавляется кнопкой **{phoenix-themes-import}**.",
            "Bir CSS temasından yalnızca renkler gelir. Bilgisayarındaki `.css` dosyası **{phoenix-themes-import}** ile eklenir.",
          ] },
        ],
      },
      {
        title: ["Your own rules with Quick CSS (since 1.6.0)", "Свои правила в быстром CSS (с 1.6.0)", "Hızlı CSS ile kendi kuralların (1.6.0'dan beri)"],
        blocks: [
          { ol: [
            ["On the same page find **{phoenix-quick-css-title}** and turn on **{phoenix-quick-css-on}**.", "На той же странице найдите **{phoenix-quick-css-title}** и включите **{phoenix-quick-css-on}**.", "Aynı sayfada **{phoenix-quick-css-title}** bölümünü bul ve **{phoenix-quick-css-on}** anahtarını aç."],
            ["Type a rule, for example the one below. It is on screen within two seconds.", "Напишите правило, например такое, как ниже. Оно появится на экране через две секунды.", "Bir kural yaz, örneğin aşağıdakini. İki saniye içinde ekrandadır."],
            ["A mistake? The page names the line, and the other rules go on working.", "Ошибка? Страница назовёт строку, а остальные правила продолжат работать.", "Hata mı var? Sayfa satırı söyler, diğer kurallar çalışmaya devam eder."],
          ] },
          { code: "#sidebar-nav { border-radius: 16px; }" },
          { p: [
            "How to find the names of Discord's parts and what can be written: [Quick CSS in the wiki](/wiki/themes#quick-css).",
            "Как узнать названия частей Discord и что можно писать: [быстрый CSS в вики](/wiki/themes#quick-css).",
            "Discord bölümlerinin adları nasıl bulunur ve neler yazılabilir: [wiki'de hızlı CSS](/wiki/themes#quick-css).",
          ] },
        ],
      },
      {
        title: ["More on the same page", "Что ещё есть на этой странице", "Aynı sayfada başka neler var"],
        blocks: [
          { ul: [
            ["**{phoenix-themes-schedule-title}:** one theme for the day, another for the night. [More](/wiki/themes#schedule)", "**{phoenix-themes-schedule-title}:** одна тема на день, другая на ночь. [Подробнее](/wiki/themes#schedule)", "**{phoenix-themes-schedule-title}:** gündüz bir tema, gece başka bir tema. [Daha fazlası](/wiki/themes#schedule)"],
            ["**{phoenix-icon-packs-title}** (since 1.6.0): Discord's icons in another style, on Windows and Linux. [More](/wiki/themes#icon-packs)", "**{phoenix-icon-packs-title}** (с 1.6.0): значки Discord в другом стиле, на Windows и Linux. [Подробнее](/wiki/themes#icon-packs)", "**{phoenix-icon-packs-title}** (1.6.0'dan beri): Discord'un simgeleri başka bir tarzda, Windows ve Linux'ta. [Daha fazlası](/wiki/themes#icon-packs)"],
            ["**{phoenix-themes-backdrop-title}** (since 1.6.0, Windows): something that moves slowly behind Discord. [More](/wiki/themes#backgrounds)", "**{phoenix-themes-backdrop-title}** (с 1.6.0, Windows): что-то медленно движется позади Discord. [Подробнее](/wiki/themes#backgrounds)", "**{phoenix-themes-backdrop-title}** (1.6.0'dan beri, Windows): Discord'un arkasında yavaşça hareket eden bir şey. [Daha fazlası](/wiki/themes#backgrounds)"],
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["My rule hid something I need. How do I undo it?", "Моё правило спрятало нужное. Как вернуть?", "Kuralım gerekli bir şeyi gizledi. Nasıl geri alırım?"],
        a: [
          "Run `phoecord theme quick-css off` in a terminal. Your rules are off, the file stays, and you can correct it.",
          "Выполните `phoecord theme quick-css off` в терминале. Правила выключатся, файл останется, и его можно исправить.",
          "Terminalde `phoecord theme quick-css off` çalıştır. Kuralların kapanır, dosya kalır ve düzeltebilirsin.",
        ],
      },
      {
        q: ["Do themes work in the ordinary Discord?", "Работают ли темы в обычном Discord?", "Temalar normal Discord'da çalışır mı?"],
        a: [
          "No, they need Discord Phoenix. In the ordinary Discord PhoeCord runs only the plugins that work on Discord's traffic.",
          "Нет, им нужен Discord Phoenix. В обычном Discord у PhoeCord работают только плагины, которые меняют трафик Discord.",
          "Hayır, Discord Phoenix gerekir. Normal Discord'da PhoeCord yalnızca Discord trafiğiyle çalışan eklentileri çalıştırır.",
        ],
      },
    ],
  },
  {
    slug: "discord-does-not-start",
    title: ["Discord with PhoeCord does not start", "Discord с PhoeCord не запускается", "PhoeCord'lu Discord açılmıyor"],
    description: [
      "Discord with PhoeCord does not open, crashes, stays on Starting or connects forever: what to try, in order, and how to open it without any plugins.",
      "Discord с PhoeCord не открывается, падает, висит на Starting или вечно подключается: что попробовать по порядку и как открыть его без плагинов.",
      "PhoeCord'lu Discord açılmıyor, çöküyor, Starting ekranında kalıyor veya bağlanamıyor: sırayla ne denenir ve eklentisiz nasıl açılır.",
    ],
    lead: [
      "Go from the top down and stop as soon as Discord opens. Your settings stay in every step.",
      "Идите сверху вниз и остановитесь, как только Discord откроется. Настройки сохраняются на каждом шаге.",
      "Yukarıdan aşağı ilerle ve Discord açılınca dur. Ayarların her adımda korunur.",
    ],
    sections: [
      {
        title: ["First, for every case", "Сначала, в любом случае", "Önce, her durumda"],
        howto: true,
        blocks: [
          { ol: [
            CLOSE_ALL,
            ["Open the PhoeCord window. If an update is ready, it is installed now.", "Откройте окно PhoeCord. Если обновление готово, оно сейчас установится.", "PhoeCord penceresini aç. Hazır bir güncelleme varsa şimdi kurulur."],
            ["Start Discord from the PhoeCord window, not from Discord's own shortcut.", "Запустите Discord из окна PhoeCord, а не собственным ярлыком Discord.", "Discord'u kendi kısayolundan değil, PhoeCord penceresinden başlat."],
            ["Since 1.6.0: if Discord crashes twice in a row, the next start is in [safe mode](/wiki/launch#safe-mode), with every plugin off. Then switch the plugins on again a few at a time.", "С 1.6.0: если Discord упал два раза подряд, следующий запуск будет в [безопасном режиме](/wiki/launch#safe-mode), со всеми выключенными плагинами. Потом включайте их снова по несколько.", "1.6.0'dan beri: Discord art arda iki kez çökerse sonraki açılış [güvenli modda](/wiki/launch#safe-mode), bütün eklentiler kapalı olur. Sonra eklentileri azar azar yeniden aç."],
          ] },
        ],
      },
      {
        title: ["What do you see?", "Что вы видите?", "Ne görüyorsun?"],
        blocks: [
          { table: {
            head: [["What you see", "Что видно", "Ne görüyorsun"], ["What to do", "Что делать", "Ne yapmalı"]],
            rows: [
              [["\"Starting\" or \"Connecting\" without end", "Бесконечное «Starting» или подключение", "Bitmeyen \"Starting\" veya bağlanma"], ["Usually the certificate is not trusted. Run `phoecord trust` and start Discord again. On Linux `certutil` must be installed", "Обычно системе не доверен сертификат. Выполните `phoecord trust` и запустите Discord снова. На Linux нужна программа `certutil`", "Çoğunlukla sertifikaya güvenilmiyordur. `phoecord trust` çalıştır ve Discord'u yeniden başlat. Linux'ta `certutil` kurulu olmalı"]],
              [["Nothing connects, and other sites do not open either", "Не подключается ничего, и другие сайты тоже не открываются", "Hiçbir şey bağlanmıyor, başka siteler de açılmıyor"], ["This is your internet, not PhoeCord", "Дело в вашем интернете, а не в PhoeCord", "Sorun PhoeCord'da değil, internetinde"]],
              [["Only Discord is not reachable", "Недоступен только Discord", "Yalnızca Discord'a ulaşılamıyor"], ["Your network may block it: [Discord is blocked](/guides/discord-blocked)", "Возможно, его блокирует ваша сеть: [Discord заблокирован](/guides/discord-blocked)", "Ağın engelliyor olabilir: [Discord engelli](/guides/discord-blocked)"]],
              [["The window opens and closes again", "Окно открывается и сразу закрывается", "Pencere açılıp kapanıyor"], ["Start it without plugins: the next section", "Запустите без плагинов: следующий раздел", "Eklentisiz başlat: sonraki bölüm"]],
              [["\"This app isn't available for your account\"", "«This app isn't available for your account»", "\"This app isn't available for your account\""], ["Phoenix was started without PhoeCord. Close it and open it from the PhoeCord window", "Phoenix запустили без PhoeCord. Закройте его и откройте из окна PhoeCord", "Phoenix, PhoeCord olmadan başlatıldı. Kapat ve PhoeCord penceresinden aç"]],
              [["Discord opens but without PhoeCord", "Discord открывается, но без PhoeCord", "Discord açılıyor ama PhoeCord yok"], ["Either it was started from its own shortcut, or PhoeCord does not know this Discord build yet: [gate-only start](/wiki/launch#gate-only)", "Либо его открыли собственным ярлыком, либо PhoeCord ещё не знает эту сборку Discord: [запуск только с обходом](/wiki/launch#gate-only)", "Ya kendi kısayolundan açıldı ya da PhoeCord bu Discord sürümünü henüz tanımıyor: [gate-only başlatma](/wiki/launch#gate-only)"]],
              [["On Linux nothing happens at all", "На Linux не происходит совсем ничего", "Linux'ta hiçbir şey olmuyor"], ["Install `libxkbcommon-x11`: [Linux](/guides/discord-phoenix-linux)", "Установите `libxkbcommon-x11`: [Linux](/guides/discord-phoenix-linux)", "`libxkbcommon-x11` kur: [Linux](/guides/discord-phoenix-linux)"]],
            ],
          } },
        ],
      },
      {
        title: ["Start without plugins", "Запуск без плагинов", "Eklentisiz başlat"],
        blocks: [
          { p: [
            "In a terminal (on Windows: PowerShell), after closing Discord. The first line needs 1.6.0 and keeps PhoeCord's pages, the second leaves out everything but the way past Discord's access screen:",
            "В терминале (на Windows это PowerShell), закрыв Discord. Первая строка работает с 1.6.0 и оставляет страницы PhoeCord, вторая убирает всё, кроме обхода экрана доступа Discord:",
            "Discord'u kapattıktan sonra terminalde (Windows'ta PowerShell). İlk satır 1.6.0 ister ve PhoeCord sayfalarını bırakır, ikincisi Discord'un erişim ekranını geçmek dışında her şeyi çıkarır:",
          ] },
          { code: "phoecord launch --channel phoenix --safe\nphoecord launch --channel phoenix --gate-only" },
          { p: [
            `Discord opens this way but not the usual way? A plugin or a part of PhoeCord is at fault. [Collect the logs](/guides/collect-logs) and tell us in [Discord](${DC}): then it can be fixed for everybody.`,
            `Так Discord открывается, а обычным способом нет? Значит, виноват плагин или часть PhoeCord. [Соберите логи](/guides/collect-logs) и напишите нам в [Discord](${DC}): тогда это можно починить для всех.`,
            `Discord böyle açılıyor ama her zamanki gibi açılmıyor mu? Sorun bir eklentide veya PhoeCord'un bir bölümündedir. [Günlükleri topla](/guides/collect-logs) ve bize [Discord](${DC}) üzerinden yaz: böylece herkes için düzeltilebilir.`,
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["Do I have to reinstall PhoeCord?", "Нужно ли переустанавливать PhoeCord?", "PhoeCord'u yeniden kurmam gerekir mi?"],
        a: [
          "Rarely. If a file is missing, for example after an antivirus took it away, install the newest version over the old one. Your settings stay.",
          "Редко. Если пропал файл, например его забрал антивирус, поставьте новую версию поверх старой. Настройки останутся.",
          "Nadiren. Bir dosya eksikse, örneğin antivirüs aldıysa, en yeni sürümü eskisinin üstüne kur. Ayarların kalır.",
        ],
      },
      {
        q: ["Where are the other problems?", "Где другие проблемы?", "Diğer sorunlar nerede?"],
        a: [
          "Plugins, themes, sound and notifications are in the wiki: [troubleshooting](/wiki/troubleshooting).",
          "Плагины, темы, звук и уведомления описаны в вики: [решение проблем](/wiki/troubleshooting).",
          "Eklentiler, temalar, ses ve bildirimler wiki'de: [sorun giderme](/wiki/troubleshooting).",
        ],
      },
    ],
  },
  {
    slug: "collect-logs",
    title: ["How to collect PhoeCord's logs", "Как собрать логи PhoeCord", "PhoeCord günlükleri nasıl toplanır?"],
    description: [
      "Collect PhoeCord's logs for a bug report with one button on Windows and Mac, or by hand on Linux, and see what is in the zip and what is hidden from it.",
      "Как собрать логи PhoeCord для сообщения об ошибке: одной кнопкой на Windows и Mac или вручную на Linux, что попадает в архив и что в нём скрыто.",
      "Hata bildirimi için PhoeCord günlüklerini Windows ve Mac'te tek düğmeyle, Linux'ta elle topla; zip'te ne var ve ne gizleniyor.",
    ],
    lead: [
      "Logs show what went wrong. With them a problem can be fixed much faster.",
      "По логам видно, что пошло не так. С ними проблему починить намного быстрее.",
      "Günlükler neyin ters gittiğini gösterir. Onlarla bir sorun çok daha hızlı düzeltilir.",
    ],
    sections: [
      {
        title: ["Windows and Mac", "Windows и Mac", "Windows ve Mac"],
        howto: true,
        blocks: [
          { ol: [
            ["Open the PhoeCord window and scroll down on the **{gui-tab-install}** tab.", "Откройте окно PhoeCord и прокрутите вниз вкладку **{gui-tab-install}**.", "PhoeCord penceresini aç ve **{gui-tab-install}** sekmesinde aşağı in."],
            ["Turn on **{gui-logs-verbose}**.", "Включите **{gui-logs-verbose}**.", "**{gui-logs-verbose}** anahtarını aç."],
            ["Restart Discord and make the problem happen again. Remember the time.", "Перезапустите Discord и повторите проблему. Запомните время.", "Discord'u yeniden başlat ve sorunu tekrar oluştur. Saati aklında tut."],
            ["Press **{gui-logs-collect}**. A zip appears in your Downloads folder.", "Нажмите **{gui-logs-collect}**. В папке загрузок появится zip.", "**{gui-logs-collect}** düğmesine bas. İndirilenler klasöründe bir zip oluşur."],
            [`Look through it, then send it in our [Discord](${DC}) and say what you did, what you saw and when.`, `Просмотрите его и пришлите в наш [Discord](${DC}). Напишите, что вы делали, что увидели и когда.`, `İçine göz at, sonra [Discord](${DC}) sunucumuzda gönder; ne yaptığını, ne gördüğünü ve saatini yaz.`],
            ["Turn **{gui-logs-verbose}** off again.", "Снова выключите **{gui-logs-verbose}**.", "**{gui-logs-verbose}** anahtarını yeniden kapat."],
          ] },
        ],
      },
      {
        title: ["Linux", "Linux", "Linux"],
        blocks: [
          { p: [
            "The button is not on Linux yet. Take the files `phoecord.log`, `loader.log` and `launch.log` from the data folder and look through them before you send them, because here nothing is hidden for you:",
            "На Linux этой кнопки пока нет. Возьмите файлы `phoecord.log`, `loader.log` и `launch.log` из папки данных и просмотрите перед отправкой, потому что здесь за вас ничего не скрыто:",
            "Bu düğme Linux'ta henüz yok. `phoecord.log`, `loader.log` ve `launch.log` dosyalarını veri klasöründen al ve göndermeden önce göz at, çünkü burada senin yerine bir şey gizlenmez:",
          ] },
          { code: "cd ~/.local/share/phoecord\nls *.log" },
        ],
      },
      {
        title: ["What is in the zip", "Что внутри архива", "Zip'in içinde ne var"],
        blocks: [
          { ul: [
            ["PhoeCord's logs, which plugins are on and, on Windows, Discord Phoenix's own logs.", "Логи PhoeCord, список включённых плагинов и, на Windows, логи самого Discord Phoenix.", "PhoeCord günlükleri, hangi eklentilerin açık olduğu ve Windows'ta Discord Phoenix'in kendi günlükleri."],
            ["Hidden: tokens, cookies, e-mails and IDs. The settings of your plugins are not in it.", "Скрыто: токены, cookie, адреса почты и ID. Настроек плагинов там нет.", "Gizlenenler: token'lar, çerezler, e-postalar ve kimlikler. Eklentilerinin ayarları içinde yoktur."],
            ["What each log is for and what its lines mean: [files and logs](/wiki/files#logs).", "Зачем нужен каждый лог и что значат строки: [файлы и логи](/wiki/files#logs).", "Her günlük ne işe yarar ve satırları ne demek: [dosyalar ve günlükler](/wiki/files#logs)."],
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["The window does not open. Where are the logs?", "Окно не открывается. Где логи?", "Pencere açılmıyor. Günlükler nerede?"],
        a: [
          "On Windows: `%APPDATA%\\phoecord`, and `loader.log` in `%LOCALAPPDATA%\\PhoeCord`. On a Mac: `~/Library/Application Support/phoecord`. On Linux: `~/.local/share/phoecord`.",
          "На Windows: `%APPDATA%\\phoecord`, а `loader.log` в `%LOCALAPPDATA%\\PhoeCord`. На Mac: `~/Library/Application Support/phoecord`. На Linux: `~/.local/share/phoecord`.",
          "Windows'ta: `%APPDATA%\\phoecord`, `loader.log` ise `%LOCALAPPDATA%\\PhoeCord` içinde. Mac'te: `~/Library/Application Support/phoecord`. Linux'ta: `~/.local/share/phoecord`.",
        ],
      },
    ],
  },
  {
    slug: "update-phoecord",
    title: ["How to update PhoeCord", "Как обновить PhoeCord", "PhoeCord nasıl güncellenir?"],
    description: [
      "PhoeCord updates itself. How to get an update right now, how to update by hand on Windows, Linux and Mac, and what to do when an update is refused.",
      "PhoeCord обновляется сам. Как получить обновление сразу, как обновить вручную на Windows, Linux и Mac и что делать, если обновление отклонено.",
      "PhoeCord kendini günceller. Güncellemeyi hemen almak, Windows, Linux ve Mac'te elle güncellemek ve güncelleme reddedilirse ne yapmak gerektiği.",
    ],
    lead: [
      "Usually you have nothing to do: a new version installs itself while Discord is closed.",
      "Обычно делать ничего не нужно: новая версия ставится сама, пока Discord закрыт.",
      "Genellikle bir şey yapman gerekmez: yeni sürüm, Discord kapalıyken kendiliğinden kurulur.",
    ],
    sections: [
      {
        title: ["Get the update now", "Получить обновление сейчас", "Güncellemeyi şimdi al"],
        howto: true,
        blocks: [
          { ol: [
            CLOSE_ALL,
            ["Open the PhoeCord window, tab **{gui-tab-settings}**.", "Откройте окно PhoeCord, вкладку **{gui-tab-settings}**.", "PhoeCord penceresinde **{gui-tab-settings}** sekmesini aç."],
            ["Press **{gui-settings-update-check}**, then **{gui-settings-update-now}**. On Linux it asks for your password.", "Нажмите **{gui-settings-update-check}**, затем **{gui-settings-update-now}**. На Linux понадобится пароль.", "**{gui-settings-update-check}**, sonra **{gui-settings-update-now}** düğmesine bas. Linux'ta parolanı sorar."],
            OPEN,
          ] },
          { p: ["In a terminal: `phoecord upgrade`.", "В терминале: `phoecord upgrade`.", "Terminalde: `phoecord upgrade`."] },
        ],
      },
      {
        title: ["By hand", "Вручную", "Elle"],
        blocks: [
          { p: [
            "[Download](/download) the new file and install it over the old one. You do not have to uninstall first, and your settings, plugins and themes stay.",
            "[Скачайте](/download) новый файл и установите поверх старого. Удалять ничего не нужно, настройки, плагины и темы останутся.",
            "Yeni dosyayı [indir](/download) ve eskisinin üstüne kur. Önce kaldırman gerekmez; ayarların, eklentilerin ve temaların kalır.",
          ] },
          { ul: [
            ["**Windows:** close Discord and PhoeCord, then run the new setup file.", "**Windows:** закройте Discord и PhoeCord и запустите новый установщик.", "**Windows:** Discord'u ve PhoeCord'u kapat, sonra yeni kurulum dosyasını çalıştır."],
            ["**Linux:** `sudo apt install ./<file>` or `sudo dnf install ./<file>`.", "**Linux:** `sudo apt install ./<file>` или `sudo dnf install ./<file>`.", "**Linux:** `sudo apt install ./<file>` veya `sudo dnf install ./<file>`."],
            ["**Mac:** drag the new PhoeCord into Applications and let it replace the old one.", "**Mac:** перетащите новый PhoeCord в «Программы» с заменой старого.", "**Mac:** yeni PhoeCord'u Uygulamalar klasörüne sürükle ve eskisinin yerine geçmesine izin ver."],
          ] },
        ],
      },
      {
        title: ["The update does not come", "Обновление не приходит", "Güncelleme gelmiyor"],
        blocks: [
          { ul: [
            ["It waits until every Discord is closed, also the ordinary one and those in the tray.", "Оно ждёт, пока закроются все Discord, в том числе обычный и те, что в трее.", "Normal olan ve sistem tepsisindekiler dahil bütün Discord'lar kapanana kadar bekler."],
            ["It was refused? Then nothing was installed: the file did not match PhoeCord's signed list. Try once more; versions before 1.0.0 have to be updated by hand once.", "Оно отклонено? Тогда ничего не установлено: файл не совпал с подписанным списком PhoeCord. Попробуйте ещё раз; версии до 1.0.0 один раз нужно обновить вручную.", "Reddedildi mi? O zaman hiçbir şey kurulmadı: dosya PhoeCord'un imzalı listesiyle eşleşmedi. Bir kez daha dene; 1.0.0'dan eski sürümler bir kez elle güncellenmelidir."],
            ["The command line archives and copies built from source never update themselves.", "Архивы с консольной программой и сборки из исходников сами не обновляются.", "Komut satırı arşivleri ve kaynak koddan derlenen kopyalar kendini güncellemez."],
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["How do I switch automatic updates off?", "Как выключить автоматические обновления?", "Otomatik güncellemeleri nasıl kapatırım?"],
        a: [
          "Turn off **{gui-settings-update-switch}** on the **{gui-tab-settings}** tab. How they work: [updates](/wiki/updates#auto-updates).",
          "Выключите **{gui-settings-update-switch}** на вкладке **{gui-tab-settings}**. Как они устроены: [обновления](/wiki/updates#auto-updates).",
          "**{gui-tab-settings}** sekmesinde **{gui-settings-update-switch}** anahtarını kapat. Nasıl çalıştıkları: [güncellemeler](/wiki/updates#auto-updates).",
        ],
      },
      {
        q: ["Does this update Discord too?", "Обновляется ли при этом и Discord?", "Bu Discord'u da günceller mi?"],
        a: [
          "No, Discord has its own updates. Which build starts and how to choose it: [Discord Phoenix builds](/wiki/launch#phoenix-builds).",
          "Нет, у Discord свои обновления. Какая сборка запускается и как её выбрать: [сборки Discord Phoenix](/wiki/launch#phoenix-builds).",
          "Hayır, Discord'un kendi güncellemeleri var. Hangi sürüm başlar ve nasıl seçilir: [Discord Phoenix sürümleri](/wiki/launch#phoenix-builds).",
        ],
      },
    ],
  },
  {
    slug: "move-settings",
    title: ["Move PhoeCord to another computer", "Перенос PhoeCord на другой компьютер", "PhoeCord'u başka bilgisayara taşımak"],
    description: [
      "Take your PhoeCord plugins, their settings and your theme to another computer with one backup file, and what you have to copy by hand.",
      "Как перенести плагины PhoeCord, их настройки и тему на другой компьютер одним файлом резервной копии и что придётся скопировать вручную.",
      "PhoeCord eklentilerini, ayarlarını ve temanı tek bir yedek dosyasıyla başka bir bilgisayara taşı; elle kopyalaman gerekenler de burada.",
    ],
    lead: [
      "One file carries your plugins, their settings and the active theme. It is good as a backup too.",
      "Один файл переносит плагины, их настройки и действующую тему. Он же годится как резервная копия.",
      "Tek bir dosya eklentilerini, ayarlarını ve etkin temayı taşır. Yedek olarak da işe yarar.",
    ],
    sections: [
      {
        title: ["With a backup file", "Файлом резервной копии", "Yedek dosyasıyla"],
        howto: true,
        blocks: [
          { ol: [
            ["On the old computer open Discord's settings and go to **{phoenix-sidebar-backup}** in PhoeCord's section.", "На старом компьютере откройте настройки Discord и в разделе PhoeCord страницу **{phoenix-sidebar-backup}**.", "Eski bilgisayarda Discord ayarlarını aç ve PhoeCord bölümünde **{phoenix-sidebar-backup}** sayfasına git."],
            ["Press **{phoenix-backup-export}** and save `phoecord-backup.toml`.", "Нажмите **{phoenix-backup-export}** и сохраните `phoecord-backup.toml`.", "**{phoenix-backup-export}** düğmesine bas ve `phoecord-backup.toml` dosyasını kaydet."],
            ["On the new computer [install PhoeCord](/guides/install-phoecord) and copy the file there.", "На новом компьютере [установите PhoeCord](/guides/install-phoecord) и скопируйте туда файл.", "Yeni bilgisayara [PhoeCord'u kur](/guides/install-phoecord) ve dosyayı oraya kopyala."],
            ["On the same page press **{phoenix-backup-import}** and pick the file.", "На той же странице нажмите **{phoenix-backup-import}** и выберите файл.", "Aynı sayfada **{phoenix-backup-import}** düğmesine bas ve dosyayı seç."],
            ["Read what will change and press **{phoenix-backup-confirm-yes}**. Restart Discord if the page asks for it.", "Прочитайте, что изменится, и нажмите **{phoenix-backup-confirm-yes}**. Перезапустите Discord, если страница об этом попросит.", "Nelerin değişeceğini oku ve **{phoenix-backup-confirm-yes}** düğmesine bas. Sayfa isterse Discord'u yeniden başlat."],
          ] },
        ],
      },
      {
        title: ["What to copy by hand", "Что скопировать вручную", "Elle kopyalanacaklar"],
        blocks: [
          { p: [
            "The file has no tokens and keys in it, so enter those again. These also stay behind; copy them while Discord and PhoeCord are closed:",
            "Токенов и ключей в файле нет, их нужно ввести заново. Не переносится и это; копируйте, закрыв Discord и PhoeCord:",
            "Dosyada token ve anahtar yoktur, bunları yeniden gir. Şunlar da geride kalır; Discord ve PhoeCord kapalıyken kopyala:",
          ] },
          { ul: [
            ["your other themes: the `themes` folder,", "другие ваши темы: папка `themes`,", "diğer temaların: `themes` klasörü,"],
            ["your own rules: `quick.css`,", "свои правила: файл `quick.css`,", "kendi kuralların: `quick.css`,"],
            ["icon packs: the `icon-packs` folder,", "наборы иконок: папка `icon-packs`,", "simge paketleri: `icon-packs` klasörü,"],
            ["plugins you added and what plugins remember: the `plugins` folder.", "добавленные плагины и то, что плагины помнят: папка `plugins`.", "eklediğin eklentiler ve eklentilerin hatırladıkları: `plugins` klasörü."],
          ] },
          { p: [
            "Where these are on your system: [files and logs](/wiki/files#folders). Do not copy `ca.pem` and `ca.key`: every computer makes its own certificate.",
            "Где они лежат на вашей системе: [файлы и логи](/wiki/files#folders). Не копируйте `ca.pem` и `ca.key`: каждый компьютер создаёт свой сертификат.",
            "Bunların sistemindeki yeri: [dosyalar ve günlükler](/wiki/files#folders). `ca.pem` ve `ca.key` dosyalarını kopyalama: her bilgisayar kendi sertifikasını oluşturur.",
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["Can I give a friend only my plugin list?", "Можно ли дать другу только список плагинов?", "Bir arkadaşıma yalnızca eklenti listemi verebilir miyim?"],
        a: [
          "Yes: **{gui-plugins-export}** on the PhoeCord window's **{gui-tab-plugins}** tab. Your friend presses **{gui-plugins-import}**.",
          "Да: кнопка **{gui-plugins-export}** на вкладке **{gui-tab-plugins}** в окне PhoeCord. Друг нажимает **{gui-plugins-import}**.",
          "Evet: PhoeCord penceresinin **{gui-tab-plugins}** sekmesinde **{gui-plugins-export}**. Arkadaşın **{gui-plugins-import}** düğmesine basar.",
        ],
      },
      {
        q: ["Does it work between Windows, Linux and Mac?", "Работает ли это между Windows, Linux и Mac?", "Windows, Linux ve Mac arasında çalışır mı?"],
        a: [
          "Yes, the file is the same everywhere. A plugin that does not exist on the other system stays off there; its [page](/plugins) says where it works.",
          "Да, файл везде одинаковый. Плагин, которого на другой системе нет, там не заработает; где он работает, написано на [его странице](/plugins).",
          "Evet, dosya her yerde aynıdır. Diğer sistemde olmayan bir eklenti orada çalışmaz; nerede çalıştığı [kendi sayfasında](/plugins) yazar.",
        ],
      },
    ],
  },
  {
    slug: "uninstall-phoecord",
    title: ["How to uninstall PhoeCord", "Как удалить PhoeCord", "PhoeCord nasıl kaldırılır?"],
    description: [
      "Remove PhoeCord from Windows, Linux or Mac completely: the right order, what goes away with it, what stays, and how to delete the rest.",
      "Как полностью удалить PhoeCord с Windows, Linux или Mac: правильный порядок, что удаляется, что остаётся и как убрать остальное.",
      "PhoeCord'u Windows, Linux veya Mac'ten tamamen kaldır: doğru sıra, onunla giden ve kalan dosyalar, geri kalanın silinmesi.",
    ],
    lead: [
      "Your Discord stays as it was before. On Linux and Mac the order of the steps matters.",
      "Discord останется таким, каким был. На Linux и Mac важен порядок шагов.",
      "Discord'un eskisi gibi kalır. Linux ve Mac'te adımların sırası önemlidir.",
    ],
    sections: [
      {
        title: ["Windows", "Windows", "Windows"],
        howto: true,
        blocks: [
          { ol: [
            ["Close Discord completely, also in the tray, and the PhoeCord window.", "Полностью закройте Discord, в том числе в трее, и окно PhoeCord.", "Discord'u sistem tepsisi dahil tamamen, PhoeCord penceresini de kapat."],
            ["Open Windows' **Settings → Apps → Installed apps**.", "Откройте **Параметры → Приложения → Установленные приложения**.", "Windows'ta **Ayarlar → Uygulamalar → Yüklü uygulamalar** bölümünü aç."],
            ["Find PhoeCord and press **Uninstall**. The certificate, the shortcuts and the start at sign-in go with it.", "Найдите PhoeCord и нажмите **Удалить**. Вместе с ним уйдут сертификат, ярлыки и автозапуск.", "PhoeCord'u bul ve **Kaldır** düğmesine bas. Sertifika, kısayollar ve oturum açılışında başlatma da onunla gider."],
          ] },
        ],
      },
      {
        title: ["Linux and Mac", "Linux и Mac", "Linux ve Mac"],
        blocks: [
          { ol: [
            CLOSE_ALL,
            ["In the PhoeCord window press **{gui-uninstall}** first (or run `phoecord uninstall`). This removes the certificate, the shortcuts and the start at sign-in.", "Сначала в окне PhoeCord нажмите **{gui-uninstall}** (или выполните `phoecord uninstall`). Так удалятся сертификат, ярлыки и автозапуск.", "Önce PhoeCord penceresinde **{gui-uninstall}** düğmesine bas (veya `phoecord uninstall` çalıştır). Bu, sertifikayı, kısayolları ve oturum açılışında başlatmayı kaldırır."],
            ["Then remove the program. Mac: move PhoeCord to the Bin. Debian, Ubuntu, Mint: `sudo apt remove phoecord`. Fedora, openSUSE: `sudo dnf remove phoecord`.", "Потом удалите саму программу. Mac: переместите PhoeCord в корзину. Debian, Ubuntu, Mint: `sudo apt remove phoecord`. Fedora, openSUSE: `sudo dnf remove phoecord`.", "Sonra programı kaldır. Mac: PhoeCord'u Çöp Sepeti'ne taşı. Debian, Ubuntu, Mint: `sudo apt remove phoecord`. Fedora, openSUSE: `sudo dnf remove phoecord`."],
          ] },
        ],
      },
      {
        title: ["What stays", "Что остаётся", "Ne kalır"],
        blocks: [
          { p: [
            "`config.toml`, your themes and the plugins you added stay, in case you come back. If you do not need them, delete PhoeCord's folders: [where they are](/wiki/files#folders).",
            "`config.toml`, ваши темы и добавленные плагины остаются на случай, если вы вернётесь. Не нужны? Удалите папки PhoeCord: [где они лежат](/wiki/files#folders).",
            "Geri dönersin diye `config.toml`, temaların ve eklediğin eklentiler kalır. Gerekmiyorlarsa PhoeCord'un klasörlerini sil: [nerede oldukları](/wiki/files#folders).",
          ] },
          { p: [
            "Discord Phoenix stays too. Without PhoeCord it opens only if Discord has given your account early access.",
            "Discord Phoenix тоже остаётся. Без PhoeCord он откроется, только если Discord дал вашему аккаунту ранний доступ.",
            "Discord Phoenix de kalır. PhoeCord olmadan yalnızca Discord hesabına erken erişim verdiyse açılır.",
          ] },
        ],
      },
    ],
    questions: [
      {
        q: ["Something could not be removed. What now?", "Что-то не удалилось. Что делать?", "Bir şey kaldırılamadı. Şimdi ne yapmalı?"],
        a: [
          "Close Discord and run `phoecord uninstall` again: PhoeCord remembers what is left and finishes it. Do this before you delete the program.",
          "Закройте Discord и выполните `phoecord uninstall` ещё раз: PhoeCord помнит, что осталось, и доделает. Сделайте это до удаления самой программы.",
          "Discord'u kapat ve `phoecord uninstall` komutunu yeniden çalıştır: PhoeCord kalanları hatırlar ve bitirir. Bunu programı silmeden önce yap.",
        ],
      },
      {
        q: ["I only want Discord without plugins for a while.", "Мне просто нужен Discord без плагинов на время.", "Yalnızca bir süre eklentisiz Discord istiyorum."],
        a: [
          "You do not have to uninstall. Start Discord with its own shortcut, or switch the plugins off on the **{phoenix-sidebar-plugins}** page.",
          "Удалять ничего не нужно. Запустите Discord его собственным ярлыком или выключите плагины на странице **{phoenix-sidebar-plugins}**.",
          "Kaldırman gerekmez. Discord'u kendi kısayoluyla başlat veya **{phoenix-sidebar-plugins}** sayfasında eklentileri kapat.",
        ],
      },
    ],
  },
];

/** One language out of the three; links inside the site get its prefix. */
function pick<X>(v: X, lang: Lang): unknown {
  if (typeof v === "string") return v.replace(/\]\(\//g, `](${t(lang).prefix}/`);
  if (Array.isArray(v)) {
    if (v.length === LANGS.length && v.every((x) => typeof x === "string")) return pick(v[LANGS.indexOf(lang)], lang);
    return v.map((x) => pick(x, lang));
  }
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, pick(x, lang)]));
  return v;
}

export const how = (lang: Lang): Guide[] => HOW.map((g) => pick(g, lang) as Guide);
