import type { Help } from "./types.ts";

export const TOOLS: Record<string, Help> = {
  SpotifyControls: {
    group: "activity",
    en: "While you play something on Spotify, a small player stands above the voice panel: cover, title, artists, five buttons and a bar you can click to jump. Your Spotify account has to be linked in Discord. The setting picks Vencord's look or PhoeCord's smaller card. A click on a button is sent to Spotify.",
    ru: "Пока вы слушаете Spotify, над голосовой панелью стоит маленький плеер: обложка, название, исполнители, пять кнопок и полоса, по которой можно перематывать. Spotify должен быть привязан к Discord. Настройка выбирает вид Vencord или более компактную карточку PhoeCord. Нажатия на кнопки уходят в Spotify.",
    tr: "Spotify'da bir şey çalarken ses panelinin üstünde küçük bir oynatıcı durur: kapak, ad, sanatçılar, beş düğme ve tıklayıp atlayabileceğin bir çubuk. Spotify hesabın Discord'a bağlı olmalı. Ayardan Vencord'un görünümünü veya PhoeCord'un daha küçük kartını seçersin. Düğmelere basınca istek Spotify'a gider.",
  },
  SpotifyTweaks: {
    group: "activity",
    en: "Discord pauses Spotify after 30 seconds of talking in voice; with this it plays on. What you listen to also stays visible while you are idle. The third setting offers Listen Along without Spotify Premium, and is off by default.",
    ru: "Discord ставит Spotify на паузу после 30 секунд разговора; с плагином музыка играет дальше. То, что вы слушаете, видно и когда вы отошли. Третья настройка предлагает слушать вместе без Spotify Premium, по умолчанию она выключена.",
    tr: "Discord, seste 30 saniye konuşunca Spotify'ı duraklatır; bununla müzik sürer. Dinlediğin şey sen boştayken de görünür. Üçüncü ayar, Spotify Premium olmadan birlikte dinlemeyi sunar ve varsayılan olarak kapalıdır.",
  },
  SpotifyCrack: {
    group: "activity",
    en: "This Vencord plugin is part of SpotifyTweaks here: the **Free Listen Along** setting (`freeListenAlong`) and the one that keeps Spotify playing in voice.",
    ru: "Этот плагин Vencord здесь входит в SpotifyTweaks: настройка совместного прослушивания без Premium (`freeListenAlong`) и та, что не даёт Spotify встать на паузу в голосовом канале.",
    tr: "Bu Vencord eklentisi burada SpotifyTweaks'in parçasıdır: Premium olmadan birlikte dinleme ayarı (`freeListenAlong`) ve Spotify'ın seste durmamasını sağlayan ayar.",
  },
  SpotifyShareCommands: {
    group: "activity",
    en: "`/phoecord track`, `/phoecord album` and `/phoecord artist` send a link to what you play on Spotify.",
    ru: "`/phoecord track`, `/phoecord album` и `/phoecord artist` отправляют ссылку на то, что играет у вас в Spotify.",
    tr: "`/phoecord track`, `/phoecord album` ve `/phoecord artist` Spotify'da çaldığın şeyin bağlantısını gönderir.",
  },
  MusicRichPresence: {
    group: "activity",
    en: "Your status shows what you listen to, read from your Last.fm or ListenBrainz page. Write your user name there and pick the service. A ListenBrainz server of your own also needs its host in `fetch_hosts` in `config.toml`. Nothing shows while Spotify is already in your status, unless you change that.",
    ru: "В статусе видно, что вы слушаете, по данным вашей страницы Last.fm или ListenBrainz. Впишите имя пользователя там и выберите сервис. Свой сервер ListenBrainz нужно ещё добавить в `fetch_hosts` в `config.toml`. Пока в статусе уже есть Spotify, ничего не показывается, если вы это не измените.",
    tr: "Durumun, Last.fm veya ListenBrainz sayfana göre ne dinlediğini gösterir. Oradaki kullanıcı adını yaz ve hizmeti seç. Kendi ListenBrainz sunucunu `config.toml` içinde `fetch_hosts` listesine de eklemen gerekir. Durumunda zaten Spotify varken, sen değiştirmedikçe bir şey gösterilmez.",
  },
  BetterActivities: {
    group: "activity",
    en: "Small icons of what people play or listen to stand in the member list, at the size you set. While PhoeCord works through its proxy, a game Discord found by itself has a plain icon. The profile card is Discord's own.",
    ru: "В списке участников стоят маленькие значки того, во что люди играют или что слушают, выбранного размера. Пока PhoeCord работает через прокси, у игры, которую Discord нашёл сам, обычный значок. Карточка в профиле остаётся от Discord.",
    tr: "Üye listesinde kişilerin oynadığı veya dinlediği şeylerin ayarladığın boyutta küçük simgeleri durur. PhoeCord proxy üzerinden çalışırken Discord'un kendi bulduğu oyunun simgesi sade olur. Profil kartı Discord'un kendisinindir.",
  },
  StatusPresets: {
    group: "activity",
    en: "Set a custom status as usual, then **{:status_presets-menu}** in your own menu, or `/phoecord status`, saves it. Later a click sets it again, with online, idle or do not disturb if you like. Up to 50, kept on this computer.",
    ru: "Поставьте статус как обычно, а **{:status_presets-menu}** в вашем меню или `/phoecord status` сохранит его. Потом его можно вернуть щелчком, при желании вместе с «в сети», «не активен» или «не беспокоить». До 50 штук, хранятся на этом компьютере.",
    tr: "Özel durumunu her zamanki gibi ayarla; kendi menündeki **{:status_presets-menu}** veya `/phoecord status` onu kaydeder. Sonra tek tıkla, istersen çevrimiçi, boşta veya rahatsız etmeyin haliyle geri koyarsın. En çok 50 tane, bu bilgisayarda saklanır.",
  },
  GameActivityToggle: {
    group: "privacy",
    en: "A controller button left of the microphone: while it is struck in red, others do not see which game you play. Spotify, your custom status and other activities stay visible. It works at once, also in the middle of a game.",
    ru: "Кнопка с геймпадом слева от микрофона: пока она перечёркнута красным, другие не видят, во что вы играете. Spotify, ваш статус и другие активности остаются видны. Действует сразу, в том числе во время игры.",
    tr: "Mikrofonun solunda bir oyun kolu düğmesi: üstü kırmızı çiziliyken diğerleri hangi oyunu oynadığını görmez. Spotify, özel durumun ve diğer etkinlikler görünür kalır. Oyunun ortasında bile hemen etki eder.",
  },
  NoTrack: {
    group: "privacy",
    en: "Discord's analytics and crash reports are not sent. This is the only plugin that is on from the start. There is nothing to set.",
    ru: "Аналитика и отчёты о сбоях Discord не отправляются. Это единственный плагин, включённый сразу. Настроек нет.",
    tr: "Discord'un analizleri ve çökme raporları gönderilmez. Baştan açık gelen tek eklentidir. Ayarı yok.",
  },
  SilentTyping: {
    group: "privacy",
    en: "Nobody sees that you are typing. A setting adds a button beside the message box to switch it while you write.",
    ru: "Никто не видит, что вы печатаете. Настройка добавляет у поля сообщения кнопку, чтобы переключать это на ходу.",
    tr: "Kimse yazdığını görmez. Bir ayar, yazarken açıp kapatman için mesaj kutusunun yanına düğme ekler.",
  },
  AnonymiseFileNames: {
    group: "privacy",
    en: "Files you upload get a random name, a fixed name or a time as their name, with a prefix if you like. The type at the end stays. You cannot choose it per file.",
    ru: "Загружаемые файлы получают случайное имя, постоянное имя или время, при желании с приставкой. Расширение остаётся. Выбрать это для отдельного файла нельзя.",
    tr: "Yüklediğin dosyalar rastgele bir ad, sabit bir ad veya zaman alır; istersen bir önekle. Uzantı kalır. Tek tek dosya için seçilemez.",
  },
  BetterSessions: {
    group: "privacy",
    en: "A **{phoenix-sidebar-sessions}** page in PhoeCord's settings lists where your account is signed in, with exact times, and lets you name each session. With the background check on, a notification comes when a new session appears. In a command: `/phoecord sessions`.",
    ru: "Страница **{phoenix-sidebar-sessions}** в настройках PhoeCord показывает, где выполнен вход в ваш аккаунт, с точным временем, и позволяет дать каждой сессии имя. С включённой фоновой проверкой о новой сессии приходит уведомление. Командой: `/phoecord sessions`.",
    tr: "PhoeCord ayarlarındaki **{phoenix-sidebar-sessions}** sayfası hesabının nerelerde açık olduğunu tam saatleriyle listeler ve her oturuma ad vermeni sağlar. Arka plan denetimi açıksa yeni bir oturumda bildirim gelir. Komutla: `/phoecord sessions`.",
  },
  SilentDelete: {
    group: "privacy",
    en: "**{:menu-silent-delete}** in your own message's menu first replaces its text, waits a moment and then deletes it, so someone who logs messages keeps the replacement. `/phoecord silentpurge` does it with your last messages. A logger that already stored the original still has it.",
    ru: "**{:menu-silent-delete}** в меню вашего сообщения сначала заменяет его текст, немного ждёт и удаляет, поэтому у того, кто сохраняет сообщения, остаётся замена. `/phoecord silentpurge` делает так с последними вашими сообщениями. Если оригинал уже сохранили, он у них останется.",
    tr: "Kendi mesajının menüsündeki **{:menu-silent-delete}** önce metnini değiştirir, biraz bekler ve sonra siler; mesajları kaydeden birinde yerine konan metin kalır. `/phoecord silentpurge` son mesajların için aynısını yapar. Asıl metni önceden kaydetmiş olanda yine durur.",
  },
  rmcord: {
    group: "tools",
    en: "Deletes your own messages in bulk. **{:menu-rmcord-delete}** in a channel's menu asks first, then works through the channel; the title bar shows how far it is, with pause and stop. `/phoecord rmcord` takes filters and schedules. It goes slowly on purpose, because Discord limits such requests, and says at the end what stayed and why. Deleted messages cannot be brought back.",
    ru: "Удаляет ваши сообщения пачкой. **{:menu-rmcord-delete}** в меню канала сначала спрашивает, потом проходит по каналу; в строке заголовка видно, сколько сделано, там же пауза и остановка. `/phoecord rmcord` принимает фильтры и расписание. Работает намеренно медленно, потому что Discord ограничивает такие запросы, и в конце говорит, что осталось и почему. Удалённые сообщения не вернуть.",
    tr: "Kendi mesajlarını toplu siler. Kanal menüsündeki **{:menu-rmcord-delete}** önce sorar, sonra kanalı baştan sona işler; başlık çubuğunda ne kadar ilerlediği, duraklatma ve durdurma vardır. `/phoecord rmcord` filtre ve zamanlama alır. Discord bu istekleri sınırladığı için bilerek yavaş çalışır ve sonunda neyin neden kaldığını söyler. Silinen mesajlar geri getirilemez.",
  },
  QuestMaster: {
    group: "tools",
    en: "Runs Discord's Quests for you. Open its window with the title bar button, the **{phoenix-sidebar-quests}** page in PhoeCord's settings or `/phoecord quests open`, pick quests and press START. It does game, stream and video quests, asks before achievement ones and skips activity ones. Up to 4 games and 8 videos at once.",
    ru: "Выполняет за вас задания Discord. Откройте окно кнопкой в строке заголовка, на странице **{phoenix-sidebar-quests}** в настройках PhoeCord или командой `/phoecord quests open`, выберите задания и нажмите START. Берёт задания с играми, трансляциями и видео, перед заданиями с достижениями спрашивает, задания с активностями пропускает. До 4 игр и 8 видео сразу.",
    tr: "Discord Görevlerini senin yerine yapar. Penceresini başlık çubuğundaki düğmeyle, PhoeCord ayarlarındaki **{phoenix-sidebar-quests}** sayfasıyla veya `/phoecord quests open` ile aç, görevleri seç ve START'a bas. Oyun, yayın ve video görevlerini yapar, başarım görevlerinden önce sorar, etkinlik görevlerini atlar. Aynı anda en çok 4 oyun ve 8 video.",
  },
  Experiments: {
    group: "tools",
    en: "Discord tests new features on some accounts. A page **{phoenix-sidebar-experiments}** in PhoeCord's settings lists the tests and lets you pick a variant for this client; it counts after a restart. In a command: `/phoecord experiments`. Some have only a number for a name, and a feature behind one may not work.",
    ru: "Discord проверяет новые функции на части аккаунтов. Страница **{phoenix-sidebar-experiments}** в настройках PhoeCord перечисляет такие проверки и позволяет выбрать вариант для этого клиента, он действует после перезапуска. Командой: `/phoecord experiments`. У некоторых вместо имени только номер, а сама функция может не работать.",
    tr: "Discord yeni özellikleri bazı hesaplarda dener. PhoeCord ayarlarındaki **{phoenix-sidebar-experiments}** sayfası bu denemeleri listeler ve bu istemci için bir seçenek belirlemeni sağlar; yeniden başlatınca geçerli olur. Komutla: `/phoecord experiments`. Bazılarının adı yalnızca bir sayıdır ve arkasındaki özellik çalışmayabilir.",
  },
  ViewRaw: {
    group: "tools",
    en: "**{:menu-view-raw}** in the menu of a message, a person or a channel shows its data as Discord sends it, in JSON, only to you. `/phoecord viewraw` does it for servers and roles too. Emails, phone numbers and the like are taken out unless you change the setting.",
    ru: "**{:menu-view-raw}** в меню сообщения, человека или канала показывает только вам данные в том виде, как их присылает Discord, в JSON. `/phoecord viewraw` умеет это и для серверов и ролей. Почта, телефон и подобное убираются, если вы не измените настройку.",
    tr: "Bir mesajın, kişinin veya kanalın menüsündeki **{:menu-view-raw}** verisini Discord'un gönderdiği haliyle, JSON olarak yalnızca sana gösterir. `/phoecord viewraw` sunucular ve roller için de yapar. Ayarı değiştirmezsen e-posta, telefon ve benzerleri çıkarılır.",
  },
};
