import type { TPage } from "./types.ts";

const HEAD: [string, string, string][] = [["Key", "Ключ", "Anahtar"], ["Default", "По умолчанию", "Varsayılan"], ["What it does", "Что делает", "Ne yapar"]];
const EMPTY: [string, string, string] = ["not set", "не задан", "ayarlı değil"];

export const PAGE: TPage = {
  slug: "config",
  group: "reference",
  title: ["The settings file, config.toml", "Файл настроек config.toml", "Ayar dosyası config.toml"],
  short: "config.toml",
  lead: [
    "Every key of config.toml with its default. You rarely need it: nearly all of this has a switch in the window or in Discord.",
    "Все ключи config.toml со значениями по умолчанию. Он нужен редко: почти для всего есть переключатель в окне или в Discord.",
    "config.toml dosyasının bütün anahtarları ve varsayılanları. Nadiren gerekir: neredeyse hepsinin pencerede veya Discord'da bir anahtarı vardır.",
  ],
  description: [
    "Every key of PhoeCord's config.toml with defaults: language, proxy, Phoenix, updates, bypass, themes, background, plugin sections and environment variables.",
    "Все ключи config.toml в PhoeCord и значения по умолчанию: язык, прокси, Phoenix, обновления, обход, темы, фон, разделы плагинов и переменные среды.",
    "PhoeCord config.toml dosyasının bütün anahtarları ve varsayılanları: dil, proxy, Phoenix, güncellemeler, engel aşma, temalar, arka plan, eklentiler.",
  ],
  sections: [
    {
      id: "config",
      title: ["Where it is and how it is read", "Где он лежит и как читается", "Nerede ve nasıl okunur"],
      blocks: [
        { table: {
          head: [["System", "Система", "Sistem"], ["File", "Файл", "Dosya"]],
          rows: [["Windows", "`%APPDATA%\\phoecord\\config.toml`"], ["Linux", "`~/.config/phoecord/config.toml`"], ["macOS", "`~/Library/Application Support/phoecord/config.toml`"]],
        } },
        { p: [
          "`phoecord paths` prints the exact place, and **{phoenix-pc-open-folder}** in Discord opens it. Changes are read when you save the file, only `listen` needs a restart of PhoeCord. If the file has a mistake, the old settings stay and the log says `config not reloaded`. Keys PhoeCord does not know are left as they are. The file is written back by PhoeCord, so your own comments may be lost.",
          "`phoecord paths` печатает точное место, а **{phoenix-pc-open-folder}** в Discord открывает папку. Изменения читаются, когда вы сохраняете файл, перезапуск PhoeCord нужен только для `listen`. Если в файле ошибка, остаются прежние настройки, а в логе появляется `config not reloaded`. Незнакомые ключи PhoeCord не трогает. Файл перезаписывает и сам PhoeCord, поэтому ваши комментарии могут пропасть.",
          "`phoecord paths` tam yerini yazar, Discord'daki **{phoenix-pc-open-folder}** klasörü açar. Değişiklikler dosyayı kaydedince okunur, yalnızca `listen` PhoeCord'un yeniden başlatılmasını ister. Dosyada hata varsa eski ayarlar kalır ve günlükte `config not reloaded` yazar. PhoeCord bilmediği anahtarlara dokunmaz. Dosyayı PhoeCord da yazar, bu yüzden kendi yorumların kaybolabilir.",
        ] },
      ],
    },
    {
      id: "config-general",
      title: ["At the top of the file", "В начале файла", "Dosyanın başında"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`listen`", "`\"127.0.0.1:18463\"`", ["Where the local proxy listens. Keep `127.0.0.1`; change the number if another program has it", "Где слушает локальный прокси. Оставьте `127.0.0.1`, а число поменяйте, если порт занят другой программой", "Yerel proxy'nin dinlediği yer. `127.0.0.1` kalsın; başka bir program kullanıyorsa sayıyı değiştir"]],
          ["`language`", EMPTY, ["`en`, `ru`, `pl`, `es` or `tr`; not set means the system's language", "`en`, `ru`, `pl`, `es` или `tr`; если не задан, язык системы", "`en`, `ru`, `pl`, `es` veya `tr`; ayarlı değilse sistemin dili"]],
          ["`upstream`", EMPTY, ["Sends PhoeCord's connections through another proxy: `socks5://host:port`, `socks5h://host:port` or `http://host:port`. No user name or password in it. The update check does not use it", "Ведёт соединения PhoeCord через другой прокси: `socks5://host:port`, `socks5h://host:port` или `http://host:port`. Без имени и пароля. Проверка обновлений его не использует", "PhoeCord'un bağlantılarını başka bir proxy'den geçirir: `socks5://host:port`, `socks5h://host:port` veya `http://host:port`. İçinde kullanıcı adı veya parola olmaz. Güncelleme denetimi bunu kullanmaz"]],
          ["`intercept`", ["Discord's API and Gateway hosts", "адреса API и Gateway в Discord", "Discord'un API ve Gateway adresleri"], ["The hosts whose traffic PhoeCord opens. Everything else passes through untouched. Leave it alone", "Адреса, трафик которых PhoeCord открывает. Остальное проходит нетронутым. Лучше не менять", "PhoeCord'un trafiğini açtığı adresler. Gerisi dokunulmadan geçer. Değiştirme"]],
          ["`clients`", "`[]`", ["Folders of Discords installed in unusual places; the window's **{gui-choose-folder}** writes it", "Папки Discord, установленных в необычных местах; их записывает кнопка **{gui-choose-folder}** в окне", "Alışılmadık yerlere kurulmuş Discord'ların klasörleri; penceredeki **{gui-choose-folder}** yazar"]],
          ["`plugins_off`", "`[]`", ["What **{phoenix-plugins-all-off}** switched off, so that it can come back", "Что выключила кнопка **{phoenix-plugins-all-off}**, чтобы это можно было вернуть", "Geri gelebilsin diye **{phoenix-plugins-all-off}** düğmesinin kapattıkları"]],
        ] } },
      ],
    },
    {
      id: "config-phoenix",
      title: "[phoenix]",
      blocks: [
        { table: { head: HEAD, rows: [
          ["`release`", "`\"stable\"`", ["Which Phoenix to start and update: `stable` or `canary`", "Какой Phoenix запускать и обновлять: `stable` или `canary`", "Hangi Phoenix başlatılıp güncellensin: `stable` veya `canary`"]],
          ["`build`", EMPTY, ["Stay on one build: `latest`, `installed` or a version such as `2.0.102170`", "Держаться одной сборки: `latest`, `installed` или версия, например `2.0.102170`", "Tek bir sürümde kal: `latest`, `installed` veya `2.0.102170` gibi bir sürüm"]],
          ["`safe_mode`", "`true`", ["One start without plugins after two crashes in a row (since 1.6.0)", "Один запуск без плагинов после двух сбоев подряд (с 1.6.0)", "Art arda iki çökmeden sonra eklentisiz bir başlatma (1.6.0'dan beri)"]],
          ["`gate_only`", "`\"auto\"`", ["`auto`, `on` or `off`: start without plugins on a build PhoeCord does not know", "`auto`, `on` или `off`: запуск без плагинов на незнакомой сборке", "`auto`, `on` veya `off`: PhoeCord'un bilmediği sürümde eklentisiz başlat"]],
          ["`access_gate`", "`true`", ["Opens past Discord's access screen", "Проходит мимо экрана доступа Discord", "Discord'un erişim ekranını geçer"]],
          ["`full_ready`", "`true`", ["Loads every server in full at start, which plugins need", "Загружает при запуске все серверы целиком, это нужно плагинам", "Başlangıçta her sunucuyu tam yükler, eklentilere gerekir"]],
          ["`transport`", "`\"auto\"`", ["`auto`, `proxy` or `in-process`", "`auto`, `proxy` или `in-process`", "`auto`, `proxy` veya `in-process`"]],
          ["`also_inject`", "`[]`", ["DLLs of other mods to load after PhoeCord's (Windows)", "DLL других модов, которые загрузятся после PhoeCord (Windows)", "PhoeCord'unkinden sonra yüklenecek başka modların DLL dosyaları (Windows)"]],
          ["`no_expiry`", "`false`", ["Keeps using a build Discord has let expire", "Продолжает работать со сборкой, срок которой истёк", "Discord'un süresini doldurduğu sürümü kullanmaya devam eder"]],
          ["`share_data`", "`false`", ["Lets builds kept beside the installed one use its data folder", "Разрешает сборкам, которые лежат рядом с установленной, пользоваться её папкой данных", "Kurulu olanın yanında duran sürümlerin onun veri klasörünü kullanmasına izin verir"]],
        ] } },
        { p: ["What these do in practice: [Starting Discord](/wiki/launch).", "Что это значит на деле: [Запуск Discord](/wiki/launch).", "Bunlar pratikte ne yapar: [Discord'u başlatmak](/wiki/launch)."] },
      ],
    },
    {
      id: "config-looks",
      title: ["Updates, looks and background", "Обновления, внешний вид и фон", "Güncellemeler, görünüm ve arka plan"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`[update] auto`", "`true`", ["Installs new PhoeCord versions by itself", "Сам ставит новые версии PhoeCord", "Yeni PhoeCord sürümlerini kendiliğinden kurar"]],
          ["`[looks] quick_css`", "`true`", ["Uses the rules in `quick.css`", "Использует правила из `quick.css`", "`quick.css` içindeki kuralları kullanır"]],
          ["`[looks] icon_pack`", EMPTY, ["The id of the icon pack in use", "id включённого набора иконок", "Kullanılan simge paketinin id'si"]],
          ["`[theme_schedule] mode`", "`\"off\"`", ["`off`, `time` or `system` (Windows)", "`off`, `time` или `system` (Windows)", "`off`, `time` veya `system` (Windows)"]],
          [["`[theme_schedule] day`, `night`", "`[theme_schedule] day`, `night`", "`[theme_schedule] day`, `night`"], EMPTY, ["The two themes", "Две темы", "İki tema"]],
          ["`[theme_schedule] day_from`", "`\"07:00\"`", ["When the day theme starts", "Когда включается дневная тема", "Gündüz temasının başladığı saat"]],
          ["`[theme_schedule] night_from`", "`\"20:00\"`", ["When the night theme starts", "Когда включается ночная тема", "Gece temasının başladığı saat"]],
          ["`[background_effect] effect`", "`\"theme\"`", ["`theme`, `none`, `gradient`, `waves`, `stars` or `aurora` (Windows)", "`theme`, `none`, `gradient`, `waves`, `stars` или `aurora` (Windows)", "`theme`, `none`, `gradient`, `waves`, `stars` veya `aurora` (Windows)"]],
          ["`[background_effect] fps`", "`30`", ["The most frames a second, 10 to 60", "Предел кадров в секунду, от 10 до 60", "Saniyedeki en çok kare, 10 ile 60 arası"]],
          ["`[background_effect] panels`", "`65`", ["How solid Discord's panels are over it, in percent", "Насколько плотные панели Discord поверх него, в процентах", "Üstündeki Discord panellerinin doluluğu, yüzde olarak"]],
          ["`[background_effect] pause_unfocused`", "`true`", ["Stands still while you use another program", "Замирает, пока вы в другой программе", "Başka bir program kullanırken durur"]],
        ] } },
      ],
    },
    {
      id: "config-bypass",
      title: "[bypass]",
      blocks: [
        { table: { head: HEAD, rows: [
          ["`mode`", "`\"off\"`", ["`off`, `light` (without a driver) or `auto` (with Flow when needed)", "`off`, `light` (без драйвера) или `auto` (с Flow, когда нужно)", "`off`, `light` (sürücüsüz) veya `auto` (gerekince Flow ile)"]],
          ["`driver`", "`false`", ["You agreed to Flow's driver", "Вы согласились на драйвер Flow", "Flow'un sürücüsünü kabul ettin"]],
          ["`pause_for_games`", "`false`", ["Stops Flow while Valorant or FACEIT runs", "Останавливает Flow, пока запущен Valorant или FACEIT", "Valorant veya FACEIT çalışırken Flow'u durdurur"]],
          ["`pick`", "`0`", ["Goes up when you press the button that looks for a method again", "Растёт, когда вы нажимаете кнопку нового поиска способа", "Yöntemi yeniden arayan düğmeye bastıkça artar"]],
        ] } },
        { p: ["More: [Blocked networks](/wiki/bypass).", "Подробнее: [Сети с блокировкой](/wiki/bypass).", "Daha fazlası: [Engelli ağlar](/wiki/bypass)."] },
      ],
    },
    {
      id: "config-plugins",
      title: "[plugins.<id>]",
      blocks: [
        { p: [
          "One section for each plugin: `enabled` switches it, the rest are its own settings. A plugin's page lists its keys and their defaults.",
          "Для каждого плагина свой раздел: `enabled` включает его, остальное его собственные настройки. Ключи и значения по умолчанию есть на странице плагина.",
          "Her eklentinin kendi bölümü vardır: `enabled` onu açar, gerisi kendi ayarlarıdır. Anahtarlar ve varsayılanları eklentinin sayfasındadır.",
        ] },
        { code: "[plugins.message_logger]\nenabled = true\ndeleteStyle = \"text\"\n\n[plugins.volume_booster]\nenabled = true\nmultiplier = 3" },
        { ul: [
          [
            "`fetch_hosts = [\"example.com\"]` in a plugin's section lets it reach one more site, for a server of your own. A plugin cannot write this itself.",
            "`fetch_hosts = [\"example.com\"]` в разделе плагина разрешает ему ещё один сайт, для вашего собственного сервера. Сам плагин записать это не может.",
            "Bir eklentinin bölümündeki `fetch_hosts = [\"example.com\"]`, kendi sunucun için ona bir site daha açar. Eklenti bunu kendisi yazamaz.",
          ],
          [
            "Two plugins have no card and are switched on only here: [ShowAllMessageButtons](/plugins/ShowAllMessageButtons) and [AlwaysTrust](/plugins/AlwaysTrust).",
            "У двух плагинов нет карточки, они включаются только здесь: [ShowAllMessageButtons](/plugins/ShowAllMessageButtons) и [AlwaysTrust](/plugins/AlwaysTrust).",
            "İki eklentinin kartı yoktur ve yalnızca buradan açılır: [ShowAllMessageButtons](/plugins/ShowAllMessageButtons) ve [AlwaysTrust](/plugins/AlwaysTrust).",
          ],
        ] },
      ],
    },
    {
      id: "environment",
      title: ["Environment variables", "Переменные среды", "Ortam değişkenleri"],
      blocks: [
        { table: { head: [["Variable", "Переменная", "Değişken"], ["What it does", "Что делает", "Ne yapar"]], rows: [
          ["`PHOECORD_CONFIG`", ["Another settings file", "Другой файл настроек", "Başka bir ayar dosyası"]],
          ["`PHOECORD_DATA`", ["Another data folder", "Другая папка данных", "Başka bir veri klasörü"]],
          ["`PHOECORD_LOG`", ["How much is logged, for example `phoecord=debug`", "Насколько подробный лог, например `phoecord=debug`", "Günlüğün ayrıntısı, örneğin `phoecord=debug`"]],
          ["`PHOECORD_SKIP`", ["Leaves parts of PhoeCord out of one start, to find which one causes a problem: [the list](https://github.com/Nanda070/phoecord/blob/main/docs/RUNBOOK.md#2b-is-it-a-phoecord-hook-phoecord_skip)", "Отключает части PhoeCord на один запуск, чтобы найти виновную: [список](https://github.com/Nanda070/phoecord/blob/main/docs/RUNBOOK.md#2b-is-it-a-phoecord-hook-phoecord_skip)", "Soruna hangisinin yol açtığını bulmak için bir başlatmada PhoeCord'un bölümlerini dışarıda bırakır: [liste](https://github.com/Nanda070/phoecord/blob/main/docs/RUNBOOK.md#2b-is-it-a-phoecord-hook-phoecord_skip)"]],
        ] } },
      ],
    },
  ],
};
