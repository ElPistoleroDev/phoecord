import type { Guide } from "./types.ts";
import { MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";

const DC = "https://discord.gg/dV3pVd2aDY";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

export const ru: Guide[] = [
  {
    slug: "vencord-for-discord-phoenix",
    title: "Vencord для Discord Phoenix",
    description: "Vencord не работает в Discord Phoenix. Как перенести плагины, их настройки и темы в PhoeCord и какие плагины Vencord там есть.",
    lead: "Сам Vencord в Phoenix не запускается. Рассказываем, как забрать с собой плагины, их настройки и темы и чего будет не хватать.",
    sections: [
      {
        title: "Почему Vencord не работает в Phoenix",
        blocks: [
          { p: "Vencord меняет JavaScript обычного приложения Discord. Phoenix написан на Rust и собран в готовую программу. JavaScript внутри нет, и зацепиться Vencord не за что." },
          { p: "PhoeCord это отдельный бесплатный мод, сделанный под Phoenix. Плагины в нём написаны заново, но называются как в Vencord, и большинство настроек тоже. Поэтому переезд получается коротким. Команда Vencord к PhoeCord отношения не имеет." },
        ],
      },
      {
        title: "Как перенести плагины и настройки",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте PhoeCord](/ru/download), установите его и откройте окно программы.",
            "На вкладке **{gui-tab-install}** нажмите **{gui-install-action}**. На компьютере ещё нет Phoenix? Вот [как получить Discord Phoenix](/ru/guides/get-discord-phoenix).",
            "Перейдите на вкладку **{gui-tab-plugins}** и нажмите **{gui-plugins-vencord}**. PhoeCord сам найдёт настройки Vencord, Vesktop или Equicord. Если не нашёл, нажмите **{gui-vencord-pick}** и укажите файл.",
            "Посмотрите на результат: PhoeCord покажет, какие плагины включил и каких у него нет.",
            `Полностью закройте Discord, в том числе в трее, и откройте его ярлыком ${SHORTCUT}. Часть плагинов заработает только после этого перезапуска.`,
          ] },
          { p: "Включаются только те плагины, которые были включены в Vencord. Настройка копируется, если у плагина PhoeCord есть такая же по имени и типу. Сам Vencord остаётся как был." },
          { p: "То же самое в терминале: `phoecord import-vencord`. Путь к `settings.json` можно указать самому через `--path`." },
        ],
      },
      {
        title: "Как перенести тему",
        howto: true,
        blocks: [
          { ol: [
            `Откройте Discord ярлыком ${SHORTCUT} и зайдите в настройки Discord.`,
            "В конце списка слева найдите раздел PhoeCord и откройте **{phoenix-sidebar-themes}**.",
            "Нажмите **{phoenix-themes-import}** и выберите файл темы `.css`.",
            "Нажмите на тему в списке. В самом Discord в разделе **Настройки → Внешний вид** должна стоять тёмная или светлая тема: цветная тема Nitro закрашивает тему PhoeCord.",
          ] },
          { p: "Переносятся только цвета. Расположение, шрифты и другие правила CSS не переносятся, потому что Phoenix не веб-страница. Midnight, system24, ClearVision и четыре варианта Catppuccin уже есть в списке, их импортировать не нужно." },
        ],
      },
      {
        title: "Известные плагины Vencord и что с ними здесь",
        blocks: [
          { p: "Это короткий список. Все плагины с настройками есть на странице [Плагины](/ru/plugins)." },
          { plugins: [
            { name: "MessageLogger", note: "Нет отдельного окна с историей правок" },
            { name: "FakeNitro", note: "Другие видят ссылку или картинку. Качество стрима: Windows" },
            { name: "PinDMs", note: "С категориями" },
            { name: "SpotifyControls" },
            { name: "PlatformIndicators" },
            { name: "Translate", note: "Текст уходит в Google Переводчик" },
            { name: "SilentTyping" },
            { name: "NoTrack", note: "Единственный включён сразу" },
            { name: "ClearURLs" },
            { name: "PermissionsViewer" },
            { name: "ViewIcons" },
            { name: "ImageZoom", note: "В Linux: отдельное окно" },
            { name: "CallTimer", note: "Время других людей: только Windows" },
            { name: "VolumeBooster", note: "Больше 200 %: только Windows" },
            { name: "ShowHiddenThings", note: "Тайм-ауты и приостановленные приглашения, без панели модератора" },
            { name: "TypingIndicator" },
            { name: "WhoReacted", note: "Без супер-реакций" },
            { name: "RoleColorEverywhere", note: "Не в опросах и не в списке реакций" },
            { name: "CharacterCounter", note: "Только Windows" },
            { name: "VoiceMessages", note: "`/phoecord voicemessage`; с 1.6.0 и кнопка в поле ввода (Windows)" },
            { name: "RelationshipNotifier" },
            { name: "ReadAllNotificationsButton" },
          ] },
        ],
      },
      {
        title: "Чего не будет",
        blocks: [
          { ul: [
            "BetterFolders, BlurNSFW, CustomIdle, IgnoreActivities, OpenInApp и VcNarrator в PhoeCord нет. CustomRPC включить нельзя.",
            "Сниппеты CSS из Vencord не работают: веб-страницы, которую они меняли, больше нет. С 1.6.0 у PhoeCord есть свой быстрый CSS с [правилами для Phoenix](/ru/wiki/themes#quick-css).",
            "Плагинам для инструментов разработчика и правкам веб-версии в Phoenix делать нечего.",
            "На Mac экранных плагинов работает меньше, чем в Windows и Linux. Подробнее: [Discord Phoenix на Mac](/ru/guides/discord-phoenix-mac).",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Можно оставить Vencord в старом Discord?", a: "Да. PhoeCord не трогает файлы Vencord, а Phoenix стоит рядом с обычным Discord." },
      { q: "PhoeCord работает и в обычном Discord?", a: "Частично. Там работают плагины, которым хватает трафика Discord, например ClearURLs и SilentTyping. Для тем, страниц настроек и кнопок нужен Phoenix." },
      { q: "Сторонние плагины Vencord (userplugins) работают?", a: "Нет, их код на TypeScript в Phoenix не запустить. Для чужих плагинов у PhoeCord свой формат: [как написать плагин](/ru/wiki/plugin-dev)." },
    ],
  },
  {
    slug: "get-discord-phoenix",
    title: "Как получить Discord Phoenix",
    description: "Два способа получить Discord Phoenix: переключатель в настройках Discord, если есть ранний доступ, или установка через PhoeCord, если страницы Phoenix нет.",
    lead: "Phoenix это новый нативный клиент Discord для компьютера. Если Discord вам его предлагает, хватит одного переключателя. Если нет, в Windows и Linux его может поставить PhoeCord.",
    sections: [
      {
        title: "Ранний доступ есть",
        howto: true,
        blocks: [
          { ol: [
            "Откройте Discord и зайдите в **Настройки → Phoenix**.",
            "Нажмите **Switch to Phoenix**. Discord перезапустится уже как Phoenix.",
          ] },
          { p: "Вернуться можно на той же странице. Переключатель действует только на этом компьютере. Обновляет такой Phoenix сам Discord." },
          { p: `Нужны плагины и темы? [Поставьте PhoeCord](/ru/download) и дальше открывайте Discord ярлыком ${SHORTCUT}. Собственный ярлык Discord запускает Phoenix без PhoeCord.` },
        ],
      },
      {
        title: "Страницы Phoenix в настройках нет",
        howto: true,
        blocks: [
          { p: "Способ для Windows 10 и 11 (x64) и для Linux (x86_64)." },
          { ol: [
            "[Скачайте PhoeCord](/ru/download), установите его и откройте окно программы.",
            "На вкладке **{gui-tab-install}** найдите карточку **{gui-phoenix-install-title}**.",
            "Оставьте **{gui-dbuild-channel-stable}** и нажмите **{gui-phoenix-install-action|Stable}**. PhoeCord скачает пакет с серверов Discord и сверит его SHA-256.",
            "Нажмите **{gui-install-action}**, если ещё не нажимали. Система может попросить подтвердить локальный сертификат PhoeCord.",
            `Откройте Discord ярлыком ${SHORTCUT} и войдите в аккаунт.`,
          ] },
          { p: "В терминале: `phoecord phoenix install`. Для Canary добавьте `--release canary`." },
        ],
      },
      {
        title: "На Mac",
        blocks: [
          { p: "На Mac PhoeCord поставить Phoenix не может, нужен ранний доступ от Discord. Когда он есть, PhoeCord работает в Phoenix на Mac с Apple Silicon: [Discord Phoenix на Mac](/ru/guides/discord-phoenix-mac)." },
        ],
      },
      {
        title: "Stable или Canary",
        blocks: [
          { p: `Берите Stable. Этот выпуск PhoeCord проверен со Stable ${STABLE}. В Canary изменения приходят раньше, и ломается он чаще. Все поддерживаемые сборки перечислены в [требованиях](/ru/wiki/start#requirements).` },
          { p: "Если в Windows вышла сборка, которую PhoeCord ещё не знает, Discord всё равно откроется, но без плагинов, пока PhoeCord не обновится." },
        ],
      },
    ],
    questions: [
      { q: "Phoenix заменит мой старый Discord?", a: "Нет. Он ставится рядом, старым можно пользоваться и дальше." },
      { q: "Discord пишет «This app isn't available for your account».", a: `Phoenix запущен без PhoeCord. Закройте его и откройте ярлыком ${SHORTCUT} или из окна PhoeCord.` },
      { q: "Discord пишет «Build expired».", a: "Сборка Discord перестаёт работать через 14 дней после выхода. Обновите её: вкладка **{gui-tab-install}**, карточка **{gui-dbuild-title}**. Если новее ничего нет, включите **{phoenix-pc-no-expiry}** на странице PhoeCord в настройках Discord. Совсем старую сборку Discord всё равно может не пустить." },
      { q: "Можно попробовать без установки?", a: "В Windows да. [PhoeCord Portable](/ru/download#portable) это одна папка с Phoenix и PhoeCord. Вне папки остаётся только локальный сертификат PhoeCord." },
    ],
  },
  {
    slug: "betterdiscord-on-discord-phoenix",
    title: "Плагины и темы BetterDiscord в Discord Phoenix",
    description: "Плагины BetterDiscord в Discord Phoenix не запускаются. Таблица: чем заменить популярные в PhoeCord, чему замены нет и как импортировать тему.",
    lead: "Файлы плагинов BetterDiscord в Phoenix не работают. Но у многих популярных есть плагин PhoeCord, который делает то же самое, а из тем можно взять цвета.",
    sections: [
      {
        title: "Что будет с файлами .plugin.js и .theme.css",
        blocks: [
          { ul: [
            "Файл `.plugin.js` это JavaScript для обычного приложения Discord. В Phoenix JavaScript нет, поэтому запустить его там нельзя ни с PhoeCord, ни без него.",
            "Файл `.theme.css` можно импортировать. Цвета перенесутся, остальной CSS нет.",
            "Список плагинов и настройки BetterDiscord не импортируются. Плагины нужно включить вручную.",
          ] },
        ],
      },
      {
        title: "Какой плагин PhoeCord делает то же самое",
        blocks: [
          { p: "Левый столбец взят из списка плагинов на betterdiscord.app 25 декабря 2026 года. Это разные плагины разных авторов, поэтому в мелочах они отличаются." },
          { matches: [
            { theirs: "CallTimeCounter", ours: ["CallTimer"] },
            { theirs: "Translator", ours: ["Translate"], note: "Через Google Переводчик" },
            { theirs: "SpotifyControls", ours: ["SpotifyControls"] },
            { theirs: "GameActivityToggle", ours: ["GameActivityToggle"] },
            { theirs: "ReadAllNotificationsButton", ours: ["ReadAllNotificationsButton"] },
            { theirs: "BetterVolume", ours: ["VolumeBooster"], note: "Больше 200 % ползунком, только Windows" },
            { theirs: "InvisibleTyping", ours: ["SilentTyping"] },
            { theirs: "ImageUtilities", ours: ["ImageZoom", "ReverseImageSearch"], note: "Два плагина, только увеличение и поиск" },
            { theirs: "PermissionsViewer", ours: ["PermissionsViewer"] },
            { theirs: "NotificationSounds", ours: ["CustomSounds"], note: "Только Windows" },
            { theirs: "DoNotTrack", ours: ["NoTrack"], note: "Включён сразу" },
            { theirs: "ShowConnections", ours: ["ShowConnections"] },
            { theirs: "EditUsers", ours: ["EditUsers"], note: "Цвет и картинки: только Windows" },
            { theirs: "QuickMention", ours: ["QuickMention"], note: "В меню сообщения, а не на панели" },
            { theirs: "PlatformIndicators", ours: ["PlatformIndicators"] },
            { theirs: "CharCounter", ours: ["CharacterCounter"], note: "Только Windows" },
            { theirs: "PinDMs", ours: ["PinDMs"] },
            { theirs: "CustomStatusPresets", ours: ["StatusPresets"] },
            { theirs: "ViewProfilePicture", ours: ["ViewIcons"] },
            { theirs: "RevealAllSpoilers", ours: ["RevealAllSpoilers"], note: "Из меню, а не кликом с Ctrl" },
            { theirs: "FreeEmojis", ours: ["FakeNitro"] },
            { theirs: "SplitLargeMessages", ours: ["SplitLargeMessages"], note: "С 1.6.0" },
            { theirs: "BetterFriendList", ours: ["BetterFriendList"], note: "С 1.6.0" },
            { theirs: "BetterFormattingRedux", ours: ["FormattingBar"], note: "Кнопок меньше, с 1.6.0" },
            { theirs: "CollapsibleUI", ours: ["CollapsibleUI"], note: "Windows и Linux, с 1.6.0" },
            { theirs: "RemovedConnectionAlerts", ours: ["RelationshipNotifier"] },
          ] },
          { p: "В PhoeCord нет замены для FriendNotifications, ChannelTabs, BetterFolders и PasscodeLock." },
        ],
      },
      {
        title: "Как включить плагины",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте PhoeCord](/ru/download), установите его и нажмите **{gui-install-action}** на вкладке **{gui-tab-install}**.",
            "Откройте вкладку **{gui-tab-plugins}**, введите название в поиск и включите плагин.",
            `Откройте Discord ярлыком ${SHORTCUT}. Тот же список есть в настройках Discord: раздел PhoeCord, страница **{phoenix-sidebar-plugins}**.`,
          ] },
        ],
      },
      {
        title: "Как импортировать тему BetterDiscord",
        howto: true,
        blocks: [
          { ol: [
            "В Phoenix откройте настройки Discord и в разделе PhoeCord выберите **{phoenix-sidebar-themes}**.",
            "Нажмите **{phoenix-themes-import}** и выберите файл `.theme.css`. На кнопке написано Vencord, но файлы тем у обоих модов одинаковые.",
            "Нажмите на новую тему в списке, чтобы включить её.",
          ] },
          { p: "Тема, в которой в основном цвета, будет похожа на оригинал. Тема, которая переставляет части окна, превратится в обычный Discord другого цвета." },
        ],
      },
    ],
    questions: [
      { q: "BetterDiscord и PhoeCord уживутся на одном компьютере?", a: "Да. BetterDiscord остаётся в обычном Discord, а PhoeCord работает в Phoenix. Это две разные программы." },
      { q: "Моего плагина нет в таблице.", a: "Поищите на странице [Плагины](/ru/plugins) по тому, что он делает. Если ничего нет, попросите в [нашем Discord](" + DC + ")." },
    ],
  },
  {
    slug: "discord-phoenix-linux",
    title: "Discord Phoenix на Linux",
    description: "Как поставить Discord Phoenix на Debian, Ubuntu, Mint, Fedora, openSUSE и Arch через PhoeCord: пакеты, библиотеки, команды и что пока не работает.",
    lead: "У Phoenix есть версия для Linux. Здесь написано, как поставить её через PhoeCord, какие библиотеки нужны и что там пока не работает.",
    sections: [
      {
        title: "Что понадобится",
        blocks: [
          { ul: [
            "Компьютер с 64-битным процессором Intel или AMD (x86_64).",
            "`libxkbcommon-x11`, без неё Phoenix не запустится. Debian, Ubuntu и Mint: `sudo apt install libxkbcommon-x11-0`. Arch: `sudo pacman -S libxkbcommon-x11`.",
            "`certutil`, чтобы система доверяла локальному сертификату PhoeCord. Debian, Ubuntu и Mint: `libnss3-tools`. Fedora: `nss-tools`. Arch: `nss`.",
          ] },
        ],
      },
      {
        title: "Установка",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте PhoeCord](/ru/download): `.deb` для Debian, Ubuntu и Mint, `.rpm` для Fedora и openSUSE.",
            "Установите файл: `sudo apt install ./<файл>` или `sudo dnf install ./<файл>`.",
            "Откройте **PhoeCord** из меню приложений.",
            "Phoenix ещё нет? На вкладке **{gui-tab-install}** нажмите **{gui-phoenix-install-action|Stable}**. PhoeCord скачает пакет для Linux с серверов Discord.",
            "Нажмите **{gui-install-action}**.",
            `Закройте Discord, если он открыт, и запустите его из меню приложений пунктом ${SHORTCUT}.`,
          ] },
          { p: "Для Arch и других дистрибутивов возьмите архив `phoecord-*-linux-x86_64.tar.gz` на странице [релизов](https://github.com/Nanda070/phoecord/releases). Это консольная программа без окна:" },
          { code: "phoecord phoenix install             # если Phoenix ещё нет\nphoecord setup                       # сертификат и прокси\nphoecord launch --channel phoenix" },
        ],
      },
      {
        title: "Что работает, а что нет",
        blocks: [
          { p: `PhoeCord поддерживает в Linux Phoenix Stable: ${list([STABLE, ...STABLE_OLDER], "ru")}. Темы, страницы настроек, пункты в меню и большинство плагинов работают.` },
          { p: "Чего в Linux нет:" },
          { ul: [
            "[CharacterCounter](/ru/plugins/CharacterCounter), громкость больше 200 % ([VolumeBooster](/ru/plugins/VolumeBooster)), [CustomSounds](/ru/plugins/CustomSounds) и [WebScreenShare](/ru/plugins/WebScreenShare).",
            "Короны владельца в списке участников и автоматического включения режима стримера.",
            "Всего, что на странице плагина названо «только Windows».",
          ] },
          { p: "[NoMiddleClickPaste](/ru/plugins/NoMiddleClickPaste), наоборот, только для Linux: с ним средняя кнопка мыши ничего не вставляет." },
        ],
      },
      {
        title: "Если что-то не так",
        blocks: [
          { ul: [
            "Discord не запускается: первым делом проверьте `libxkbcommon-x11`.",
            "Discord бесконечно подключается: система не доверяет сертификату. Поставьте `certutil`, выполните `phoecord trust` и запустите Discord снова.",
            "PhoeCord нигде не видно: скорее всего, Discord запущен своим пунктом меню. Если нет, загляните в `loader.log` в папке `~/.local/share/phoecord/`.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "А с Discord из Flatpak работает?", a: "PhoeCord видит Phoenix в папке Flatpak, но запуск снаружи песочницы не проверяли. Возьмите тот Phoenix, который ставит PhoeCord." },
      { q: "Как PhoeCord обновляется в Linux?", a: "Версии из `.deb` и `.rpm` сами ищут обновления. Чтобы поставить обновление, окно PhoeCord спросит ваш пароль. Архив сам не обновляется." },
      { q: "Как его удалить?", a: "Нажмите **{gui-uninstall}** в окне PhoeCord, затем выполните `sudo apt remove phoecord` или `sudo dnf remove phoecord`." },
    ],
  },
  {
    slug: "discord-phoenix-mac",
    title: "Discord Phoenix на Mac",
    description: "Discord Phoenix с плагинами и темами на Mac с Apple Silicon: что нужно, как пройти предупреждения macOS и какие плагины там не работают.",
    lead: "PhoeCord работает в Phoenix на Mac с Apple Silicon. По дороге macOS попросит несколько разрешений. Здесь они разобраны по порядку.",
    sections: [
      {
        title: "Что понадобится",
        blocks: [
          { ul: [
            "Mac с чипом M1 или новее. Для Mac на Intel готовой сборки нет, только [сборка из исходников](/ru/wiki/development#build).",
            "macOS 13 Ventura или новее.",
            "Discord Phoenix от самого Discord: **Настройки → Phoenix → Switch to Phoenix**. Поставить Phoenix на Mac сам PhoeCord не может. Если такой страницы в настройках нет, остаётся ждать раннего доступа.",
          ] },
        ],
      },
      {
        title: "Установка PhoeCord",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте](/ru/download) `.dmg` для Apple Silicon и перетащите **PhoeCord** в «Программы».",
            "Откройте PhoeCord. macOS напишет, что не может проверить приложение. Нажмите **Готово**, а не «Переместить в Корзину».",
            "Откройте **Системные настройки → Конфиденциальность и безопасность**, прокрутите до строки про PhoeCord и нажмите **Всё равно открыть**. Это нужно один раз.",
            "На вкладке **{gui-tab-install}** нажмите **{gui-install-action}**. macOS спросит пароль, чтобы доверять локальному сертификату PhoeCord.",
            "Discord Phoenix нет в списке? Значит, macOS прячет папку Discord. Нажмите **{gui-open-privacy}**, откройте «Полный доступ к диску», включите PhoeCord и нажмите **{gui-check-again}**.",
            "Полностью закройте Discord. Потом откройте его из окна PhoeCord или приложением `Discord … (PhoeCord)`, которое PhoeCord кладёт в вашу личную папку «Программы». Его легко найти через Spotlight.",
          ] },
          { p: "Discord, открытый из Dock или Finder, запускается без PhoeCord." },
        ],
      },
      {
        title: "Что работает",
        blocks: [
          { p: `На Mac PhoeCord поддерживает Phoenix Stable ${list(MACOS, "ru")}. Работают плагины, которые меняют трафик Discord, страницы настроек PhoeCord, темы, пункты в контекстных меню и часть экранных плагинов.` },
          { p: "Остальные экранные плагины выключены: на Apple Silicon их ещё не перенесли. Страница «Плагины» в PhoeCord их помечает. PhoeCord запускает собственную переподписанную копию Phoenix и не меняет приложение Discord, поэтому войти в аккаунт, возможно, придётся ещё раз." },
        ],
      },
      {
        title: "Если что-то не так",
        blocks: [
          { ul: [
            "macOS пишет, что PhoeCord повреждён: выполните в Терминале `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` и откройте приложение снова.",
            "Discord не запускается, потому что macOS не доверяет сертификату: выполните в Терминале `phoecord trust` и введите пароль от Mac.",
            "После обновления до 1.5.10 или новее Phoenix пропал из списка: уберите PhoeCord из «Полного доступа к диску» и добавьте ещё раз.",
            "«Build expired»: включите **{phoenix-pc-no-expiry}** на странице PhoeCord в настройках Discord.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Можно открыть Phoenix на Mac через PhoeCord без раннего доступа?", a: "Нет. Скачать Phoenix там он не может, и экран доступа самого Discord в нынешних сборках для Mac тоже не обходит." },
      { q: "Как удалить PhoeCord?", a: "Сначала нажмите **{gui-uninstall}** в окне PhoeCord, затем перенесите приложение в Корзину." },
    ],
  },
  {
    slug: "discord-blocked",
    title: "Discord не открывается из-за блокировки",
    description: "Discord заблокирован в вашей сети? Как включить экспериментальный обход блокировок в PhoeCord, что значит каждый статус и что делать, если не помогло.",
    lead: "В PhoeCord есть экспериментальная вкладка, которая сама ищет путь к Discord. В вашей сети она может и не сработать. Вот как её попробовать.",
    sections: [
      {
        title: "Что делает обход",
        blocks: [
          { p: "PhoeCord отдельно проверяет вход, чат, а также картинки и файлы. Если они отвечают, он ничего не меняет. Если нет, пробует способы один за другим и запоминает, что сработало в этой сети." },
          { p: "Меняться должен только трафик Discord. Другие сайты и игры остаются как были, через чужие серверы ваш трафик не идёт. Если сеть выдаёт для Discord ложные адреса, PhoeCord спрашивает настоящие у публичного DNS (Cloudflare, Google или AdGuard)." },
          { note: "Это экспериментальная функция. В вашей сети она может не сработать, а если в сети что-то поменяют, может перестать работать. Пока вы её не включите, она выключена." },
        ],
      },
      {
        title: "Как включить",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте PhoeCord](/ru/download), установите его и нажмите **{gui-install-action}** на вкладке **{gui-tab-install}**.",
            "Перейдите на вкладку **{gui-tab-bypass}** и включите **{gui-bypass-switch}**. В пункте **{gui-bypass-far}** пока оставьте **{gui-bypass-far-light}**.",
            "Полностью закройте Discord, в том числе в трее, и откройте его из окна PhoeCord.",
            "Смотрите на вкладку **{gui-tab-bypass}**. Первый поиск может занять несколько минут. **{gui-bypass-working}** значит, что вход и чат работают.",
            "Один раз зайдите в голосовой канал. Если вас не слышно, подождите минуту, выйдите и зайдите снова: PhoeCord попробует для голоса другой способ.",
          ] },
          { p: "Без драйвера голосу можно помочь только в Discord Phoenix на Windows." },
        ],
      },
      {
        title: "Windows: если этого мало",
        blocks: [
          { p: "На той же вкладке нажмите **{gui-bypass-flow-download}**, затем **{gui-bypass-ask-go}**. Windows один раз спросит права администратора. Flow добавляет службу, которую PhoeCord запускает только при необходимости, и WinDivert, драйвер, который умеет менять сетевые пакеты." },
          { ul: [
            "Антивирус может ругаться на WinDivert. Если он заблокирует файл, PhoeCord продолжит работать без Flow.",
            "Античит игры может не принять драйвер. Переключатель **{gui-bypass-games-switch}** на это время выключает Flow. Сам он выключен, пока вы его не включите.",
            "Кнопка **{gui-bypass-flow-remove}** на карточке Flow убирает с компьютера службу, драйвер и папку.",
          ] },
        ],
      },
      {
        title: "Что значит статус",
        blocks: [
          { table: { head: ["Статус", "Что делать"], rows: [
            ["{gui-bypass-not-running}", "Откройте Discord из окна PhoeCord"],
            ["{gui-bypass-checking}", "Подождите, PhoeCord пробует способы"],
            ["{gui-bypass-working}", "Ничего. Ниже видно каждую часть отдельно"],
            ["{gui-bypass-failed}", "Нажмите **{gui-bypass-pick-button}**, в Windows скачайте Flow или попробуйте другую сеть"],
            ["{gui-bypass-offline}", "На блокировку не похоже. Проверьте интернет"],
            ["{gui-bypass-other-tool}", "Включён zapret, GoodbyeDPI или что-то похожее. Оставьте что-то одно"],
            ["{gui-bypass-upstream}", "Discord идёт через прокси со вкладки **{gui-tab-settings}**. Сотрите его там, если хотите, чтобы PhoeCord искал сам"],
          ] } },
        ],
      },
      {
        title: "Если ничего не помогло",
        blocks: [
          { ul: [
            "Закройте другие программы для обхода и VPN и нажмите **{gui-bypass-pick-button}**. Или оставьте ту, которая у вас работает, и выключите обход в PhoeCord.",
            "Попробуйте другую сеть, например раздачу с телефона.",
            "Есть свой прокси? Впишите его на вкладке **{gui-tab-settings}**, пункт **{gui-settings-upstream}**.",
            "Discord зависает ещё до появления окна? Это его программа обновления, способы без драйвера на неё не действуют.",
            "Напишите нам в [Discord](" + DC + ") или на [GitHub](https://github.com/Nanda070/phoecord/issues) и приложите `bypass-status.json` из папки данных PhoeCord (Windows: `%APPDATA%\\phoecord`). Адресов и названий сетей в нём нет.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Это VPN?", a: "Нет. Сервера посередине нет, ваш адрес остаётся прежним. Меняется только то, как компьютер общается с Discord." },
      { q: "Другие заблокированные сайты откроются?", a: "Нет, это только для Discord." },
      { q: "У меня уже есть VPN или zapret. Нужно ли это?", a: "Если Discord у вас работает, нет. PhoeCord может и сам ходить через ваш прокси: **{gui-tab-settings}**, **{gui-settings-upstream}**." },
    ],
  },
];
