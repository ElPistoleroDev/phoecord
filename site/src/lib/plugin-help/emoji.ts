import type { Help } from "./types.ts";

export const EMOJI: Record<string, Help> = {
  FakeNitro: {
    group: "emoji", on: "YPP",
    en: "Pick any emoji or sticker and send it. Without Nitro it goes out as a link to a small picture; you see it as an emoji, other people see the picture or the link. The plugin also unlocks Discord's colour themes and app icons, and on Windows every quality in the Go Live window. Discord's servers can still limit a stream. A Nitro theme picked this way stays on this computer.",
    ru: "Выберите любой эмодзи или стикер и отправьте. Без Nitro он уходит ссылкой на маленькую картинку: вы видите эмодзи, другие видят картинку или ссылку. Плагин также открывает цветовые темы и значки приложения Discord, а на Windows любое качество в окне трансляции. Серверы Discord всё равно могут ограничить поток. Выбранная так тема Nitro остаётся на этом компьютере.",
    tr: "İstediğin emoji veya çıkartmayı seç ve gönder. Nitro yoksa küçük bir resmin bağlantısı olarak gider: sen emoji görürsün, diğerleri resmi veya bağlantıyı görür. Eklenti Discord'un renk temalarını ve uygulama simgelerini, Windows'ta da Yayın penceresindeki her kaliteyi açar. Discord'un sunucuları yayını yine de sınırlayabilir. Böyle seçilen Nitro teması bu bilgisayarda kalır.",
  },
  FavoriteEmojiFirst: {
    group: "emoji",
    en: "Type `:` and your favourite emoji come first in the list. They are first in the picker's \"Frequently Used\" row too. There is nothing to set.",
    ru: "Наберите `:`, и избранные эмодзи будут в списке первыми. Первыми они стоят и в ряду часто используемых окна эмодзи. Настроек нет.",
    tr: "`:` yazınca listede önce favori emojilerin gelir. Seçicinin sık kullanılanlar satırında da öndedirler. Ayarı yok.",
  },
  CopyEmojiMarkdown: {
    group: "emoji",
    en: "**{:menu-copy-emoji-markdown}** in the menu of a message with custom emoji copies them the way Discord writes them, `<:name:id>`, from the text, the reactions and forwarded messages.",
    ru: "**{:menu-copy-emoji-markdown}** в меню сообщения с эмодзи серверов копирует их в записи Discord, `<:имя:id>`, из текста, реакций и пересланных сообщений.",
    tr: "Özel emojisi olan bir mesajın menüsündeki **{:menu-copy-emoji-markdown}** emojileri Discord'un yazdığı biçimde, `<:ad:id>` olarak kopyalar; metinden, tepkilerden ve iletilen mesajlardan alır.",
  },
  ExpressionManager: {
    group: "emoji",
    en: "**{:em-menu}** in the menu of a message with a custom emoji opens a window: copy the emoji to a server you manage, or rename and delete emoji of your servers. Discord checks your permissions and the server's free places.",
    ru: "**{:em-menu}** в меню сообщения с эмодзи сервера открывает окно: можно скопировать эмодзи на сервер, которым вы управляете, или переименовать и удалить эмодзи своих серверов. Права и свободные места проверяет Discord.",
    tr: "Özel emojisi olan bir mesajın menüsündeki **{:em-menu}** bir pencere açar: emojiyi yönettiğin bir sunucuya kopyalayabilir, sunucularının emojilerini yeniden adlandırıp silebilirsin. İzinlerini ve sunucudaki boş yerleri Discord denetler.",
  },
  NoServerEmojis: {
    group: "emoji", on: "YNN",
    en: "The list you get after `:` in the message box shows only the standard emoji. The picker, reactions and a typed `:name:` still know your servers' emoji. The choice of the current server only does nothing yet.",
    ru: "В списке после `:` в поле сообщения остаются только стандартные эмодзи. Окно выбора, реакции и набранное `:имя:` эмодзи серверов по-прежнему знают. Вариант «только текущий сервер» пока ничего не меняет.",
    tr: "Mesaj kutusunda `:` yazınca çıkan listede yalnızca standart emojiler kalır. Seçici, tepkiler ve yazdığın `:ad:` sunucu emojilerini yine tanır. Yalnızca bulunduğun sunucu seçeneği henüz bir şey yapmıyor.",
  },
  MoreQuickReactions: {
    group: "emoji",
    en: "The bar that appears over a message shows as many of your favourite reactions as you set, 1 to 20. In one check on Windows the number did not change; a later fix has not been checked on a running Discord.",
    ru: "Панель над сообщением показывает столько ваших частых реакций, сколько вы зададите, от 1 до 20. В одной проверке на Windows число не поменялось; более позднее исправление на работающем Discord ещё не проверяли.",
    tr: "Mesajın üzerinde çıkan çubuk, sık kullandığın tepkilerden ayarladığın kadarını gösterir, 1 ile 20 arası. Windows'taki bir denemede sayı değişmedi; sonraki düzeltme çalışan bir Discord'da henüz denenmedi.",
  },
  SuperReactionTweaks: {
    group: "emoji", on: "YPP",
    en: "With Nitro the reaction picker opens with Super Reaction already on (Windows). Since 1.6.0 a setting sends every reaction you add as a super reaction, on every system; when Discord refuses, a normal one is added.",
    ru: "С Nitro окно реакций открывается с уже включённой суперреакцией (Windows). С 1.6.0 есть настройка, с которой любая ваша реакция уходит суперреакцией, на всех системах; если Discord откажет, ставится обычная.",
    tr: "Nitro varsa tepki seçici Süper Tepki açık olarak gelir (Windows). 1.6.0'dan beri bir ayar, eklediğin her tepkiyi her sistemde süper tepki olarak gönderir; Discord reddederse normal tepki eklenir.",
  },
  GreetStickerPicker: {
    group: "emoji",
    en: "Choose which sticker the \"Wave to say hi!\" button sends, or up to three at once. As a normal reply, the greeting has no limit of three stickers. The button itself still shows Discord's own sticker.",
    ru: "Выберите, какой стикер отправляет кнопка приветствия новичка, или до трёх сразу. В виде обычного ответа приветствие не ограничено тремя стикерами. На самой кнопке по-прежнему нарисован стикер Discord.",
    tr: "Yeni üyeye el sallama düğmesinin hangi çıkartmayı göndereceğini, istersen aynı anda en çok üçünü seç. Normal yanıt olarak gönderildiğinde üç çıkartma sınırı yoktur. Düğmenin üzerinde yine Discord'un çıkartması görünür.",
  },
  StickerPaste: {
    group: "emoji",
    en: "A sticker you pick waits and goes out with your next message in that channel, up to three. A notice only you see says so. If Discord restarts first, the sticker is dropped. There is nothing to set.",
    ru: "Выбранный стикер ждёт и уходит вместе с вашим следующим сообщением в этом канале, до трёх штук. Об этом говорит заметка, видимая только вам. Если Discord раньше перезапустится, стикер пропадёт. Настроек нет.",
    tr: "Seçtiğin çıkartma bekler ve o kanaldaki sonraki mesajınla birlikte gider, en çok üç tane. Bunu yalnızca senin gördüğün bir not söyler. Discord daha önce yeniden başlarsa çıkartma silinir. Ayarı yok.",
  },
  GifPaste: {
    group: "emoji", on: "YNN",
    en: "A GIF you pick goes into the message box as a link, so you can write something with it. The link also stays on the clipboard. There is nothing to set.",
    ru: "Выбранный GIF попадает в поле сообщения ссылкой, и к нему можно дописать текст. Ссылка остаётся и в буфере обмена. Настроек нет.",
    tr: "Seçtiğin GIF mesaj kutusuna bağlantı olarak gelir, yanına bir şey yazabilirsin. Bağlantı panoda da kalır. Ayarı yok.",
  },
  BetterGifPicker: {
    group: "emoji", on: "YYS",
    en: "The GIF picker opens on your favourites instead of the front page. Back leads to the front page. There is nothing to set.",
    ru: "Окно GIF открывается на избранном, а не на главной. «Назад» ведёт на главную. Настроек нет.",
    tr: "GIF seçici ana sayfa yerine favorilerinle açılır. Geri düğmesi ana sayfaya götürür. Ayarı yok.",
  },
  GifProviderSwitcher: {
    group: "emoji",
    en: "Choose whether Discord's GIF search asks Tenor, Giphy or Klipy, in the settings or with the buttons on the picker. The service you choose gets what you search for.",
    ru: "Выберите, где Discord ищет GIF: в Tenor, Giphy или Klipy, в настройках или кнопками в самом окне. Выбранный сервис получает ваши запросы.",
    tr: "Discord'un GIF aramasının Tenor'a mı, Giphy'ye mi, Klipy'ye mi sorulacağını ayarlardan veya seçicideki düğmelerden seç. Seçtiğin hizmet aradığın kelimeleri alır.",
  },
  GifNames: {
    group: "emoji",
    en: "Give a GIF a name with `/phoecord gifname`, then write `:name:` in a message and the GIF is sent. There is no page with all your named GIFs and no suggestions while you type.",
    ru: "Дайте GIF имя через `/phoecord gifname`, потом напишите `:имя:` в сообщении, и GIF отправится. Страницы со всеми названными GIF и подсказок при наборе нет.",
    tr: "`/phoecord gifname` ile bir GIF'e ad ver, sonra mesajda `:ad:` yaz ve GIF gönderilir. Adlandırdığın GIF'lerin sayfası ve yazarken öneri yok.",
  },
  petpet: {
    group: "emoji",
    en: "`/phoecord petpet` makes a GIF of a hand patting an avatar or a picture you give. The hand's frames are downloaded from GitHub.",
    ru: "`/phoecord petpet` делает GIF, где рука гладит аватар или вашу картинку. Кадры с рукой скачиваются с GitHub.",
    tr: "`/phoecord petpet` bir elin avatarı veya verdiğin resmi okşadığı bir GIF yapar. El kareleri GitHub'dan indirilir.",
  },
  // Comes with 1.6.0 (branch fix/sticker-picker-server-icons).
  StickerServerIcons: {
    group: "emoji", on: "YYN",
    en: "The sticker picker shows server icons where Discord leaves empty places. The empty places are a mistake of Discord's own: a build where Discord has fixed it is left as it is. There is nothing to set.",
    ru: "В выборе стикеров видны иконки серверов там, где Discord оставляет пустые места. Пустые места это ошибка самого Discord: сборку, где он её исправил, плагин не трогает. Настроек нет.",
    tr: "Çıkartma seçici, Discord'un boş bıraktığı yerlerde sunucu simgelerini gösterir. Boş yerler Discord'un kendi hatasıdır: Discord'un düzelttiği bir sürüme dokunulmaz. Ayarı yok.",
  },
};
