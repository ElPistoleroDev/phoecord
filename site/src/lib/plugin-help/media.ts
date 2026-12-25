import type { Help } from "./types.ts";

export const MEDIA: Record<string, Help> = {
  ImageZoom: {
    group: "media", on: "YPS",
    en: "Open a picture in Discord's viewer and turn the wheel to zoom; hold the left button for a round lens. The settings change the speed, the direction and the lens. The lens needs Windows 10 version 2004 or later. On Linux use **{:menu-zoom-image}** in the message's menu, which opens a zoom window.",
    ru: "Откройте картинку в просмотрщике Discord и крутите колесо, чтобы приблизить; зажмите левую кнопку, чтобы появилась лупа. Скорость, направление и лупа настраиваются. Для лупы нужна Windows 10 версии 2004 или новее. На Linux есть пункт **{:menu-zoom-image}** в меню сообщения, он открывает окно с приближением.",
    tr: "Bir resmi Discord'un görüntüleyicisinde aç ve yakınlaştırmak için tekerleği çevir; büyüteç için sol tuşu basılı tut. Hız, yön ve büyüteç ayarlanabilir. Büyüteç Windows 10 2004 veya sonrasını ister. Linux'ta mesaj menüsündeki **{:menu-zoom-image}** bir yakınlaştırma penceresi açar.",
  },
  FixImagesQuality: {
    group: "media",
    en: "Pictures in chat load in better quality; with the setting on, in the original file's. The original loads slower. Discord's full-screen viewer is not changed.",
    ru: "Картинки в чате загружаются в лучшем качестве, а с настройкой в качестве исходного файла. Исходные грузятся дольше. Полноэкранный просмотр Discord не меняется.",
    tr: "Sohbetteki resimler daha iyi kaliteyle, ayar açıksa asıl dosyanın kalitesiyle yüklenir. Asıl dosyalar daha yavaş yüklenir. Discord'un tam ekran görüntüleyicisi değişmez.",
  },
  ImageFilename: {
    group: "media",
    en: "**{:menu-image-filenames}** in the menu of a message with pictures shows their file names in a notification, or the whole link with the setting. GIFs from Tenor, Giphy and Imgur always show the link.",
    ru: "**{:menu-image-filenames}** в меню сообщения с картинками показывает имена файлов в уведомлении, а с настройкой всю ссылку. Для GIF с Tenor, Giphy и Imgur всегда показывается ссылка.",
    tr: "Resimli bir mesajın menüsündeki **{:menu-image-filenames}** dosya adlarını bir bildirimde gösterir; ayarla tüm bağlantıyı gösterir. Tenor, Giphy ve Imgur GIF'lerinde her zaman bağlantı görünür.",
  },
  ImageLink: {
    group: "media",
    en: "Discord hides the link when a message is nothing but a link to a picture. With this on the link stays. There is nothing to set.",
    ru: "Если в сообщении только ссылка на картинку, Discord её прячет. С этим плагином ссылка остаётся. Настроек нет.",
    tr: "Mesaj yalnızca bir resim bağlantısından oluşuyorsa Discord bağlantıyı gizler. Bu açıkken bağlantı kalır. Ayarı yok.",
  },
  NoMosaic: {
    group: "media", on: "YNN",
    en: "Several pictures or videos in one message stand one under another, each at its own size, not in a grid. The setting for inline videos does nothing yet.",
    ru: "Несколько картинок или видео в одном сообщении стоят друг под другом, каждое в своём размере, а не сеткой. Настройка про видео в чате пока ничего не делает.",
    tr: "Bir mesajdaki birden çok resim veya video ızgara yerine alt alta, kendi boyutunda durur. Satır içi video ayarı henüz bir şey yapmıyor.",
  },
  ViewIcons: {
    group: "media",
    en: "The menus of people and servers get entries such as **{:menu-view-avatar}**, **{:menu-view-banner}** and **{:menu-view-icon}**; a click on an avatar or a banner works too. The picture opens in a window with **{:window-open-browser}**. Size and format are in the settings.",
    ru: "В меню людей и серверов появляются пункты вроде **{:menu-view-avatar}**, **{:menu-view-banner}** и **{:menu-view-icon}**; можно и щёлкнуть сам аватар или баннер. Картинка открывается в окне с кнопкой **{:window-open-browser}**. Размер и формат задаются в настройках.",
    tr: "Kişilerin ve sunucuların menülerine **{:menu-view-avatar}**, **{:menu-view-banner}** ve **{:menu-view-icon}** gibi satırlar gelir; avatara veya afişe tıklamak da olur. Resim, içinde **{:window-open-browser}** düğmesi olan bir pencerede açılır. Boyut ve biçim ayarlardadır.",
  },
  ReverseImageSearch: {
    group: "media",
    en: "**{:menu-search-image}** in the menu of a message with a picture opens a window with seven search engines and a button for all of them. It takes the first picture of the message. The engine you pick opens in your browser and gets the picture's address.",
    ru: "**{:menu-search-image}** в меню сообщения с картинкой открывает окно с семью поисковиками и кнопкой для всех сразу. Берётся первая картинка сообщения. Выбранный поисковик открывается в браузере и получает адрес картинки.",
    tr: "Resimli bir mesajın menüsündeki **{:menu-search-image}** yedi arama motorunun ve hepsi için bir düğmenin olduğu bir pencere açar. Mesajın ilk resmini alır. Seçtiğin motor tarayıcında açılır ve resmin adresini alır.",
  },
  ReplaceGoogleSearch: {
    group: "media",
    en: "**{:menu-search-text}** in a message's menu searches its text, or the part you type, with one of eleven engines or your own. Pick one engine in the settings to skip the choice. The search opens in your browser.",
    ru: "**{:menu-search-text}** в меню сообщения ищет его текст или часть, которую вы введёте, в одном из одиннадцати поисковиков или в вашем собственном. Чтобы не выбирать каждый раз, задайте один в настройках. Поиск открывается в браузере.",
    tr: "Mesaj menüsündeki **{:menu-search-text}** mesajın metnini veya yazdığın bölümü on bir motordan biriyle ya da kendi motorunla arar. Her seferinde seçmemek için ayarlardan birini belirle. Arama tarayıcında açılır.",
  },
  CopyFileContents: {
    group: "media",
    en: "**{:menu-copy-file-contents}** in the menu of a message with a text file copies what is in it. With several files a window asks which one. Files over 1 MiB are refused.",
    ru: "**{:menu-copy-file-contents}** в меню сообщения с текстовым файлом копирует его содержимое. Если файлов несколько, окно спросит, какой. Файлы больше 1 МиБ не копируются.",
    tr: "Metin dosyası olan bir mesajın menüsündeki **{:menu-copy-file-contents}** dosyanın içeriğini kopyalar. Birden çok dosya varsa bir pencere hangisi olduğunu sorar. 1 MiB'den büyük dosyalar reddedilir.",
  },
  DirectFileDownload: {
    group: "media",
    en: "**{:menu-download-attachments}** in a message's menu saves every attachment to your Downloads folder under its own name, never over a file that is there. With an upstream proxy set, the links open in the browser instead.",
    ru: "**{:menu-download-attachments}** в меню сообщения сохраняет все вложения в папку «Загрузки» под их именами и никогда не затирает существующий файл. Если задан вышестоящий прокси, ссылки вместо этого открываются в браузере.",
    tr: "Mesaj menüsündeki **{:menu-download-attachments}** tüm ekleri kendi adlarıyla İndirilenler klasörüne kaydeder, var olan bir dosyanın üzerine yazmaz. Üst proxy ayarlıysa bağlantılar bunun yerine tarayıcıda açılır.",
  },
  PdfPreview: {
    group: "media", on: "YNN",
    en: "**{:menu-pdf-preview}** in the menu of a message with a PDF opens it in a window with zoom, search and print. Up to 16 MB; nothing is saved to disk, scripts and links in the file are blocked. Without Microsoft's WebView2 the link opens in the browser.",
    ru: "**{:menu-pdf-preview}** в меню сообщения с PDF открывает его в окне с масштабом, поиском и печатью. До 16 МБ; на диск ничего не сохраняется, скрипты и ссылки в файле заблокированы. Без WebView2 от Microsoft ссылка открывается в браузере.",
    tr: "PDF'li bir mesajın menüsündeki **{:menu-pdf-preview}** dosyayı yakınlaştırma, arama ve yazdırma olan bir pencerede açar. En çok 16 MB; diske bir şey kaydedilmez, dosyadaki betikler ve bağlantılar engellenir. Microsoft WebView2 yoksa bağlantı tarayıcıda açılır.",
  },
  PictureInPicture: {
    group: "media", on: "YPS",
    en: "The ⧉ button on a video in chat (Windows) or **{:menu-picture-in-picture}** in the message's menu plays it in a small window over your other windows. The video in Discord goes on by itself, and the small one starts from the beginning.",
    ru: "Кнопка ⧉ на видео в чате (Windows) или **{:menu-picture-in-picture}** в меню сообщения открывает его в маленьком окне поверх остальных. Видео в самом Discord при этом продолжает идти, а маленькое начинается сначала.",
    tr: "Sohbetteki videonun üzerindeki ⧉ düğmesi (Windows) veya mesaj menüsündeki **{:menu-picture-in-picture}** videoyu diğer pencerelerin üstünde küçük bir pencerede oynatır. Discord'daki video kendi başına sürer, küçük olan baştan başlar.",
  },
  BetterYouTubeEmbeds: {
    group: "media",
    en: "YouTube videos in chat play without ads, and videos whose owner blocked them for Discord play too. A video may take a few seconds to start.",
    ru: "Видео YouTube в чате идут без рекламы, а запрещённые владельцем для Discord тоже воспроизводятся. Видео может начинаться с задержкой в несколько секунд.",
    tr: "Sohbetteki YouTube videoları reklamsız oynar; sahibinin Discord için engellediği videolar da oynar. Videonun başlaması birkaç saniye sürebilir.",
  },
  Dearrow: {
    group: "media",
    en: "Titles and thumbnails of YouTube embeds are replaced with calmer ones people wrote for DeArrow. By default only titles; the setting adds thumbnails, which Discord may refuse to load. The plugin asks `sponsor.ajay.app` about the videos you see.",
    ru: "Заголовки и обложки YouTube в чате заменяются на более спокойные, которые люди написали для DeArrow. По умолчанию только заголовки, настройка добавляет обложки, но Discord может их не загрузить. Плагин спрашивает `sponsor.ajay.app` о видео, которые вы видите.",
    tr: "YouTube gömülerinin başlıkları ve küçük resimleri, insanların DeArrow için yazdığı daha sakin olanlarla değişir. Varsayılan olarak yalnızca başlıklar; ayar küçük resimleri de ekler ama Discord bunları yüklemeyebilir. Eklenti gördüğün videoları `sponsor.ajay.app` adresine sorar.",
  },
  FixSpotifyEmbeds: {
    group: "media",
    en: "Spotify players in chat are very loud. Set their volume from 0 to 100 percent; a change counts from the next start of Discord.",
    ru: "Плееры Spotify в чате играют очень громко. Задайте им громкость от 0 до 100 процентов; изменение действует со следующего запуска Discord.",
    tr: "Sohbetteki Spotify oynatıcıları çok yüksek sesle çalar. Sesini yüzde 0 ile 100 arasında ayarla; değişiklik Discord'un bir sonraki açılışından sonra geçerli olur.",
  },
  BetterGifAltText: {
    group: "media",
    en: "A GIF file without a description gets one made from its file name, for screen readers. GIFs from Discord's GIF picker have none. There is nothing to set.",
    ru: "GIF-файл без описания получает описание из имени файла, для программ чтения с экрана. У GIF из окна выбора Discord его нет. Настроек нет.",
    tr: "Açıklaması olmayan GIF dosyası, ekran okuyucular için dosya adından bir açıklama alır. Discord'un GIF seçicisindeki GIF'lerde yoktur. Ayarı yok.",
  },
  AlwaysAnimate: {
    group: "media",
    en: "Avatars, banners, server icons, emoji, GIFs and stickers move all the time, not only under the mouse, also in Discord's Game Mode. Your account's settings are not changed. Status emoji, gradient role colours and nameplates stay as they are.",
    ru: "Аватары, баннеры, значки серверов, эмодзи, GIF и стикеры движутся всегда, а не только под мышью, и в игровом режиме Discord тоже. Настройки аккаунта не меняются. Эмодзи статуса, градиентные цвета ролей и таблички с именами остаются как есть.",
    tr: "Avatarlar, afişler, sunucu simgeleri, emojiler, GIF'ler ve çıkartmalar yalnızca farenin altında değil, Discord'un Oyun Modu'nda bile hep hareket eder. Hesabının ayarları değişmez. Durum emojileri, geçişli rol renkleri ve ad plakaları olduğu gibi kalır.",
  },
  MediaPlaybackSpeed: {
    group: "media", on: "YYN",
    en: "The speed slider on videos and the speed button on voice messages go from 0.25x to 3x, and voices keep their pitch. Each of the two has a switch. Ordinary audio files have no speed control, and there is no speed to start with by default.",
    ru: "Ползунок скорости у видео и кнопка скорости у голосовых сообщений работают от 0.25x до 3x, высота голоса не меняется. У каждого свой переключатель. У обычных аудиофайлов скорости нет, задать начальную скорость тоже нельзя.",
    tr: "Videolardaki hız kaydırıcısı ve sesli mesajlardaki hız düğmesi 0.25x ile 3x arasında çalışır, sesin tonu değişmez. İkisinin de ayrı anahtarı var. Normal ses dosyalarında hız ayarı yoktur, varsayılan bir başlangıç hızı da seçilemez.",
  },
};
