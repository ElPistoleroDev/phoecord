import type { TPage } from "./types.ts";

const DATA: [string, string, string] = ["data folder", "папка данных", "veri klasörü"];
const CONF: [string, string, string] = ["settings folder", "папка настроек", "ayar klasörü"];
const LOCAL: [string, string, string] = ["`%LOCALAPPDATA%\\PhoeCord` on Windows, else the data folder", "`%LOCALAPPDATA%\\PhoeCord` на Windows, иначе папка данных", "Windows'ta `%LOCALAPPDATA%\\PhoeCord`, yoksa veri klasörü"];
const HEAD: [string, string, string][] = [["File", "Файл", "Dosya"], ["Where", "Где", "Nerede"], ["What it is", "Что это", "Nedir"]];

export const PAGE: TPage = {
  slug: "files",
  group: "reference",
  title: ["Files and logs", "Файлы и логи", "Dosyalar ve günlükler"],
  lead: [
    "Where PhoeCord keeps its settings, plugins, themes and logs on each system, and how to read a log.",
    "Где PhoeCord хранит настройки, плагины, темы и логи на каждой системе и как читать лог.",
    "PhoeCord'un ayarlarını, eklentilerini, temalarını ve günlüklerini her sistemde nerede tuttuğu ve bir günlüğün nasıl okunduğu.",
  ],
  description: [
    "PhoeCord's folders on Windows, Linux and macOS, every file it creates, which log is which, and what the common lines in the logs mean.",
    "Папки PhoeCord на Windows, Linux и macOS, все файлы, которые он создаёт, какой лог за что отвечает и что значат частые строки.",
    "PhoeCord'un Windows, Linux ve macOS'taki klasörleri, oluşturduğu dosyalar, hangi günlüğün ne olduğu ve sık görülen satırların anlamı.",
  ],
  sections: [
    {
      id: "folders",
      title: ["The folders", "Папки", "Klasörler"],
      blocks: [
        { table: {
          head: ["", "Windows", "Linux", "macOS"],
          rows: [
            [["Settings folder", "Папка настроек", "Ayar klasörü"], "`%APPDATA%\\phoecord`", "`~/.config/phoecord`", "`~/Library/Application Support/phoecord`"],
            [["Data folder", "Папка данных", "Veri klasörü"], "`%APPDATA%\\phoecord`", "`~/.local/share/phoecord`", "`~/Library/Application Support/phoecord`"],
            [["The program and its loader", "Программа и её загрузчик", "Program ve yükleyicisi"], "`%LOCALAPPDATA%\\PhoeCord`", ["the system's program folders", "системные папки программ", "sistemin program klasörleri"], "`/Applications/PhoeCord.app`"],
          ],
        } },
        { p: [
          "Only on Linux are settings and data in two places. `phoecord paths` prints the folders of your computer; the window's **{gui-tab-settings}** tab opens them. PhoeCord Portable keeps all of it in its own folder.",
          "Настройки и данные лежат в разных местах только на Linux. `phoecord paths` печатает папки вашего компьютера, а вкладка **{gui-tab-settings}** в окне их открывает. PhoeCord Portable держит всё в своей папке.",
          "Ayarlar ve veriler yalnızca Linux'ta iki ayrı yerdedir. `phoecord paths` bilgisayarındaki klasörleri yazar, penceredeki **{gui-tab-settings}** sekmesi onları açar. PhoeCord Portable hepsini kendi klasöründe tutar.",
        ] },
      ],
    },
    {
      id: "data",
      title: ["What PhoeCord creates", "Что создаёт PhoeCord", "PhoeCord'un oluşturdukları"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`config.toml`", CONF, ["Your settings: [config.toml](/wiki/config)", "Ваши настройки: [config.toml](/wiki/config)", "Ayarların: [config.toml](/wiki/config)"]],
          ["`theme.toml`", CONF, ["The theme in use", "Действующая тема", "Kullanılan tema"]],
          ["`quick.css`", CONF, ["Your own rules over the theme", "Ваши правила поверх темы", "Temanın üstündeki kendi kuralların"]],
          ["`themes/`", DATA, ["The list of themes; `.links.json` in it remembers where a theme from a link came from", "Список тем; `.links.json` внутри помнит, откуда взята тема по ссылке", "Tema listesi; içindeki `.links.json` bağlantıdan gelen temanın nereden geldiğini hatırlar"]],
          ["`icon-packs/`", DATA, ["Installed icon packs", "Установленные наборы иконок", "Kurulu simge paketleri"]],
          ["`plugins/<id>/`", DATA, ["Plugins you added, and what each plugin remembers (`kv.json`)", "Плагины, которые вы добавили, и то, что каждый плагин помнит (`kv.json`)", "Eklediğin eklentiler ve her eklentinin hatırladıkları (`kv.json`)"]],
          ["`plugins/message_logger/messages.jsonl`", DATA, ["Kept messages, only when MessageLogger's setting for keeping them on disk is on", "Сохранённые сообщения, только если в MessageLogger включено хранение на диске", "Saklanan mesajlar, yalnızca MessageLogger'ın diskte tutma ayarı açıksa"]],
          ["`ca.pem`, `ca.key`", DATA, ["PhoeCord's local certificate and its key: [Privacy and security](/wiki/privacy). Never give `ca.key` to anybody", "Локальный сертификат PhoeCord и его ключ: [Приватность и безопасность](/wiki/privacy). Никому не давайте `ca.key`", "PhoeCord'un yerel sertifikası ve anahtarı: [Gizlilik ve güvenlik](/wiki/privacy). `ca.key` dosyasını kimseye verme"]],
          ["`install.log`", DATA, ["Every step the setup made, so that uninstalling can undo it", "Каждый шаг установки, чтобы удаление могло его отменить", "Kaldırırken geri alınabilsin diye kurulumun her adımı"]],
          ["`updates/`", DATA, ["The state of PhoeCord's updates and a downloaded installer", "Состояние обновлений PhoeCord и скачанный установщик", "PhoeCord güncellemelerinin durumu ve indirilmiş kurulum dosyası"]],
          ["`safe-mode/`", DATA, ["The last starts of each Discord, for safe mode (since 1.6.0)", "Последние запуски каждого Discord, для безопасного режима (с 1.6.0)", "Güvenli mod için her Discord'un son başlatmaları (1.6.0'dan beri)"]],
          ["`phoenix-check.json`", DATA, ["What PhoeCord found out about your Phoenix build. Delete it to check again", "Что PhoeCord узнал о вашей сборке Phoenix. Удалите, чтобы проверить заново", "PhoeCord'un Phoenix sürümün hakkında öğrendikleri. Yeniden denetlemek için sil"]],
          ["`bypass-status.json`, `bypass-networks.json`", DATA, ["What the bypass tried and what worked, without addresses or network names", "Что пробовал обход и что сработало, без адресов и названий сетей", "Engel aşmanın denedikleri ve işe yarayanlar, adres ve ağ adı olmadan"]],
          ["`element-ids.json`", DATA, ["Names of Discord's parts, only after `phoecord theme elements on`", "Названия частей Discord, только после `phoecord theme elements on`", "Discord bölümlerinin adları, yalnızca `phoecord theme elements on` sonrasında"]],
          ["`app-icon/`", DATA, ["Icons made by AppIcon (Windows)", "Значки, которые сделал AppIcon (Windows)", "AppIcon'un yaptığı simgeler (Windows)"]],
          ["`dev-token`", DATA, ["The key to `phoecord dev console`, new at every start", "Ключ для `phoecord dev console`, новый при каждом запуске", "`phoecord dev console` anahtarı, her başlatmada yenidir"]],
          ["`locators.json`", LOCAL, ["Where things are inside your Discord build, found once per build", "Где что находится в вашей сборке Discord, ищется один раз на сборку", "Discord sürümünün içinde neyin nerede olduğu, sürüm başına bir kez bulunur"]],
        ] } },
        { p: [
          "Uninstalling removes what PhoeCord made and keeps `config.toml`, themes and the plugins you added: [Uninstalling](/guides/uninstall-phoecord).",
          "Удаление убирает то, что создал PhoeCord, и оставляет `config.toml`, темы и добавленные вами плагины: [Удаление](/guides/uninstall-phoecord).",
          "Kaldırma, PhoeCord'un oluşturduklarını siler; `config.toml`, temalar ve eklediğin eklentiler kalır: [Kaldırma](/guides/uninstall-phoecord).",
        ] },
      ],
    },
    {
      id: "logs",
      title: ["The logs", "Логи", "Günlükler"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`phoecord.log`", DATA, ["What the proxy and the plugins on Discord's traffic did", "Что делали прокси и плагины, работающие с трафиком", "Proxy'nin ve trafikle çalışan eklentilerin yaptıkları"]],
          ["`loader.log`", LOCAL, ["What the part inside Discord Phoenix did: pages, themes, plugins on screen", "Что делала часть внутри Discord Phoenix: страницы, темы, плагины на экране", "Discord Phoenix'in içindeki bölümün yaptıkları: sayfalar, temalar, ekrandaki eklentiler"]],
          ["`launch.log`", DATA, ["The last start of Discord from the PhoeCord window", "Последний запуск Discord из окна PhoeCord", "Discord'un PhoeCord penceresinden son başlatılışı"]],
          ["`proxy.log`", DATA, ["More detail, only with **{gui-logs-verbose}** on", "Подробности, только если включено **{gui-logs-verbose}**", "Daha çok ayrıntı, yalnızca **{gui-logs-verbose}** açıkken"]],
          ["`phoenix-update.log`", DATA, ["Downloads of Discord Phoenix builds", "Загрузки сборок Discord Phoenix", "Discord Phoenix sürümlerinin indirilmesi"]],
          ["`plugins/quest_master/questmaster.log`", DATA, ["QuestMaster's own log", "Собственный лог QuestMaster", "QuestMaster'ın kendi günlüğü"]],
        ] } },
        { p: [
          "**{gui-logs-collect}** in the window puts them in one zip and hides tokens, cookies, e-mails and IDs: [Collecting logs](/guides/collect-logs). Common lines:",
          "**{gui-logs-collect}** в окне складывает их в один zip и скрывает токены, cookie, почту и ID: [Как собрать логи](/guides/collect-logs). Частые строки:",
          "Penceredeki **{gui-logs-collect}** bunları tek bir zip'e koyar ve token'ları, çerezleri, e-postaları ve kimlikleri gizler: [Günlükleri toplamak](/guides/collect-logs). Sık görülen satırlar:",
        ] },
        { table: { head: [["Line", "Строка", "Satır"], ["What it means", "Что значит", "Anlamı"]], rows: [
          ["`launched with transport …`", ["How this start reaches Discord's traffic", "Как этот запуск добирается до трафика Discord", "Bu başlatmanın Discord trafiğine nasıl ulaştığı"]],
          ["`config not reloaded`", ["A mistake in `config.toml`, the old settings are used", "Ошибка в `config.toml`, работают прежние настройки", "`config.toml` dosyasında hata var, eski ayarlar kullanılıyor"]],
          ["`…: off (…)`", ["A part of a plugin is off, with the reason. Often this Discord build does not have what it needs", "Часть плагина выключена, в скобках причина. Чаще всего в этой сборке Discord нет нужного", "Bir eklentinin bir bölümü kapalı, nedeni parantezde. Çoğu zaman bu Discord sürümünde gereken yoktur"]],
          ["`ipc: no proxy reachable`", ["Discord was started without PhoeCord's proxy", "Discord запущен без прокси PhoeCord", "Discord, PhoeCord'un proxy'si olmadan başlatıldı"]],
          ["`UnknownIssuer`, `BadCertificate`", ["PhoeCord's certificate is not trusted: run `phoecord trust`", "Сертификату PhoeCord не доверяют: выполните `phoecord trust`", "PhoeCord'un sertifikasına güvenilmiyor: `phoecord trust` çalıştır"]],
          ["`safe mode: …`", ["What safe mode counted and did", "Что посчитал и сделал безопасный режим", "Güvenli modun saydıkları ve yaptıkları"]],
          ["`refused a connection`", ["Something that is not on this computer tried to use the proxy", "К прокси пытались подключиться не с этого компьютера", "Bu bilgisayarda olmayan bir şey proxy'yi kullanmaya çalıştı"]],
        ] } },
      ],
    },
  ],
};
