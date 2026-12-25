import type { Help } from "./types.ts";

export const LOOK: Record<string, Help> = {
  ClientTheme: {
    group: "look",
    en: "Pick one colour and Discord's greys take its shade, also under a PhoeCord theme. It applies at once. With the default colour it also paints Discord's own Nitro colour theme grey, so switch the plugin off if you use one.",
    ru: "Выберите один цвет, и серые оттенки Discord примут его тон, в том числе под темой PhoeCord. Применяется сразу. С цветом по умолчанию плагин красит в серый и цветовую тему Nitro самого Discord, поэтому выключите его, если пользуетесь такой темой.",
    tr: "Bir renk seç, Discord'un grileri onun tonunu alır; PhoeCord temasının altında da. Hemen uygulanır. Varsayılan renkle Discord'un Nitro renk temasını da griye boyar, böyle bir tema kullanıyorsan eklentiyi kapat.",
  },
  RadialStatus: {
    group: "look", on: "YPS",
    en: "The status is a coloured ring around the avatar. The small dot goes away on Windows and stays elsewhere. Only avatars that have a status get a ring: not in the voice list, not in chat. There is nothing to set.",
    ru: "Статус показан цветным кольцом вокруг аватара. Маленькая точка пропадает на Windows, на других системах остаётся. Кольцо есть только у аватаров со статусом: не в голосовом списке и не в чате. Настроек нет.",
    tr: "Durum, avatarın çevresinde renkli bir halkadır. Küçük nokta Windows'ta kalkar, diğer sistemlerde kalır. Yalnızca durumu olan avatarlar halka alır: ses listesinde ve sohbette yoktur. Ayarı yok.",
  },
  ColorSighted: {
    group: "look",
    en: "Every status mark is a plain round dot in its own colour, without the moon, the bar and the ring. There is nothing to set. The phone icon stays.",
    ru: "Каждая отметка статуса становится простой круглой точкой своего цвета, без луны, черты и кольца. Настроек нет. Значок телефона остаётся.",
    tr: "Her durum işareti; ay, çizgi ve halka olmadan kendi renginde düz yuvarlak bir nokta olur. Ayarı yok. Telefon simgesi kalır.",
  },
  BetterSettings: {
    group: "look", on: "YPP",
    en: "Discord's settings open and close at once, without the fade. On Windows a second switch, off by default, sorts the right-click menu of the settings cog into submenus.",
    ru: "Настройки Discord открываются и закрываются сразу, без затухания. На Windows второй переключатель, по умолчанию выключенный, раскладывает меню правого клика по шестерёнке на подменю.",
    tr: "Discord'un ayarları solma olmadan hemen açılıp kapanır. Windows'ta varsayılan olarak kapalı ikinci bir anahtar, ayar dişlisinin sağ tık menüsünü alt menülere ayırır.",
  },
  HideNitroClutter: {
    group: "look", on: "YPP",
    en: "Takes away what sells Nitro and the shop: the quest card above your name and the Nitro, Shop and Quests rows above your DMs; the \"In case you missed it\" row too if you switch it on. What is found depends on the system: the quest card on Windows and Linux, the rows on Linux and on Macs with Apple Silicon (there from the second start). On Windows the rows can stay.",
    ru: "Убирает рекламу Nitro и магазина: карточку задания над вашим именем и строки Nitro, магазина и заданий над ЛС, а если включить, и строку «На случай, если вы пропустили». Что находится, зависит от системы: карточка на Windows и Linux, строки на Linux и на Mac с Apple Silicon (там со второго запуска). На Windows строки могут остаться.",
    tr: "Nitro ve mağaza satmaya çalışan yerleri kaldırır: adının üstündeki görev kartı ve DM'lerin üstündeki Nitro, Mağaza ve Görevler satırları; açarsan kaçırdıkların satırı da. Neyin bulunduğu sisteme bağlıdır: görev kartı Windows ve Linux'ta, satırlar Linux'ta ve Apple Silicon Mac'lerde (orada ikinci açılıştan itibaren). Windows'ta satırlar kalabilir.",
  },
  NoAnimations: {
    group: "look",
    en: "New and deleted messages appear and go at once, without a fade.",
    ru: "Новые и удалённые сообщения появляются и пропадают сразу, без затухания.",
    tr: "Yeni ve silinen mesajlar solma olmadan hemen görünür ve kaybolur.",
  },
  NoTypingAnimation: {
    group: "look",
    en: "The dots of \"is typing\" stand still, so they cost no processor time. There is nothing to set.",
    ru: "Точки в строке «печатает» стоят на месте и не тратят процессор. Настроек нет.",
    tr: "\"Yazıyor\" noktaları hareket etmez, böylece işlemci harcamaz. Ayarı yok.",
  },
  TypingTweaks: {
    group: "look",
    en: "The line under the chat that says who is typing gets their avatars and role colours. When several people type, two are named and the rest counted.",
    ru: "Строка под чатом, где написано, кто печатает, получает аватары и цвета ролей. Если печатают несколько, двое названы, остальные посчитаны.",
    tr: "Sohbetin altındaki kimin yazdığını söyleyen satır avatarları ve rol renklerini alır. Birkaç kişi yazıyorsa ikisinin adı yazılır, kalanı sayılır.",
  },
  DontRoundMyTimestamps: {
    group: "look",
    en: "Relative times are rounded down: something from 7.6 years ago says 7 years, not 8. There is nothing to set.",
    ru: "Относительное время округляется вниз: событие 7,6 года назад подписано «7 лет», а не «8». Настроек нет.",
    tr: "Göreli süreler aşağı yuvarlanır: 7,6 yıl önceki bir şey 8 değil 7 yıl önce yazar. Ayarı yok.",
  },
  LoadingQuotes: {
    group: "look", on: "YYN",
    en: "Write your own lines, separated by the sign in the settings, and one of them shows on Discord's loading screen in place of the tip. Discord's own tips can stay in the draw. Vencord's list of quotes is not included.",
    ru: "Впишите свои фразы через разделитель из настроек, и одна из них появится на экране загрузки Discord вместо совета. Советы Discord можно оставить в выборке. Списка цитат Vencord здесь нет.",
    tr: "Ayarlardaki işaretle ayırarak kendi satırlarını yaz; biri Discord'un yükleme ekranında ipucunun yerine çıkar. Discord'un kendi ipuçları da kurada kalabilir. Vencord'un alıntı listesi yoktur.",
  },
  oneko: {
    group: "look",
    en: "A small cat runs after the mouse over Discord's window. Its picture is downloaded from GitHub once per start. There is nothing to set.",
    ru: "Маленький кот бегает за мышью по окну Discord. Его картинка скачивается с GitHub раз за запуск. Настроек нет.",
    tr: "Discord penceresinde küçük bir kedi farenin peşinden koşar. Resmi her açılışta bir kez GitHub'dan indirilir. Ayarı yok.",
  },
  AppIcon: {
    group: "look", on: "YNN",
    en: "Pick one of ten colours, your own colour, or your own picture (PNG, JPEG, GIF or ICO) for the icon of Discord Phoenix. It is used on PhoeCord's shortcuts, the taskbar and the window. Discord's own shortcuts and the tray icon stay. Not in the portable version.",
    ru: "Выберите для значка Discord Phoenix один из десяти цветов, свой цвет или свою картинку (PNG, JPEG, GIF или ICO). Он ставится на ярлыки PhoeCord, панель задач и окно. Ярлыки самого Discord и значок в трее не меняются. В портативной версии не работает.",
    tr: "Discord Phoenix simgesi için on renkten birini, kendi rengini veya kendi resmini (PNG, JPEG, GIF veya ICO) seç. PhoeCord kısayollarında, görev çubuğunda ve pencerede kullanılır. Discord'un kendi kısayolları ve tepsi simgesi değişmez. Taşınabilir sürümde yoktur.",
  },
  UnlockedAvatarZoom: {
    group: "look",
    en: "When you crop a new avatar, the slider zooms in further, up to the number you set (2 to 16; Discord's own is 2).",
    ru: "При обрезке нового аватара ползунок приближает сильнее, до заданного числа (от 2 до 16, у Discord 2).",
    tr: "Yeni avatarını kırparken kaydırıcı ayarladığın sayıya kadar daha çok yakınlaştırır (2 ile 16 arası, Discord'unki 2).",
  },
  ShowAllMessageButtons: {
    group: "look", on: "YYN",
    en: "The bar over a message always shows the buttons you otherwise get with Shift held down. It has no card on the Plugins page: write `enabled = true` under `[plugins.show_all_message_buttons]` in `config.toml` and restart Discord.",
    ru: "Панель над сообщением всегда показывает кнопки, которые обычно видны с зажатым Shift. Карточки на странице плагинов нет: впишите `enabled = true` в раздел `[plugins.show_all_message_buttons]` файла `config.toml` и перезапустите Discord.",
    tr: "Mesajın üzerindeki çubuk, normalde Shift basılıyken çıkan düğmeleri hep gösterir. Eklentiler sayfasında kartı yok: `config.toml` içinde `[plugins.show_all_message_buttons]` altına `enabled = true` yaz ve Discord'u yeniden başlat.",
  },
  NoF1: {
    group: "look", on: "YYS",
    en: "F1 no longer opens Discord's help page. It works once a channel has been open. There is nothing to set.",
    ru: "F1 больше не открывает справку Discord. Работает после того, как был открыт хоть один канал. Настроек нет.",
    tr: "F1 artık Discord'un yardım sayfasını açmaz. Bir kanal açıldıktan sonra çalışır. Ayarı yok.",
  },
  AlwaysTrust: {
    group: "look", on: "YYS",
    en: "Links and files open without Discord's warning about unknown sites and suspicious files. It has no card on the Plugins page: write `enabled = true` under `[plugins.always_trust]` in `config.toml` and restart Discord. `domain` and `file` are on, `protocol` (links that open other programs) is off. Those warnings protect you from harmful links, so think before you switch them off.",
    ru: "Ссылки и файлы открываются без предупреждений Discord о незнакомых сайтах и подозрительных файлах. Карточки на странице плагинов нет: впишите `enabled = true` в раздел `[plugins.always_trust]` файла `config.toml` и перезапустите Discord. `domain` и `file` включены, `protocol` (ссылки, открывающие другие программы) выключен. Эти предупреждения защищают от вредных ссылок, подумайте, прежде чем их убирать.",
    tr: "Bağlantılar ve dosyalar, Discord'un tanınmayan siteler ve şüpheli dosyalar uyarısı olmadan açılır. Eklentiler sayfasında kartı yok: `config.toml` içinde `[plugins.always_trust]` altına `enabled = true` yaz ve Discord'u yeniden başlat. `domain` ve `file` açık, `protocol` (başka programları açan bağlantılar) kapalıdır. Bu uyarılar seni zararlı bağlantılardan korur, kapatmadan önce düşün.",
  },
  CollapsibleUI: {
    group: "look", on: "YPN",
    en: "The panels button in the title bar opens a menu of parts to hide: the server list, the channel list, the member list, your user panel, the message box's buttons and the title bar's extra buttons. The same menu brings them back. On Windows each part can have a key, the channel list has Ctrl+Shift+B, and a hidden list shows while the mouse is at its edge. During a call the channel list and the panel with the microphone stay. Switching the plugin off works at once.",
    ru: "Кнопка панелей в строке заголовка открывает меню частей, которые можно скрыть: список серверов, список каналов, список участников, ваша панель, кнопки поля сообщения и лишние кнопки строки заголовка. То же меню их возвращает. На Windows каждой части можно дать клавиши, у списка каналов это Ctrl+Shift+B, а скрытый список показывается, пока мышь у его края. Во время звонка список каналов и панель с микрофоном остаются. Выключение плагина действует сразу.",
    tr: "Başlık çubuğundaki paneller düğmesi gizlenebilecek bölümlerin menüsünü açar: sunucu listesi, kanal listesi, üye listesi, kendi panelin, mesaj kutusunun düğmeleri ve başlık çubuğunun ek düğmeleri. Aynı menü onları geri getirir. Windows'ta her bölüme bir kısayol verilebilir, kanal listesininki Ctrl+Shift+B'dir ve gizli liste fare kenarındayken görünür. Aramadayken kanal listesi ve mikrofonun olduğu panel kalır. Eklentiyi kapatmak hemen etki eder.",
  },
};
