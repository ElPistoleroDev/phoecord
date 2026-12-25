import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "glossary",
  group: "reference",
  title: ["Glossary", "Словарь", "Sözlük"],
  lead: ["The words this wiki uses, explained in a line.", "Слова, которые встречаются в вики, каждое в одну строку.", "Bu wiki'de geçen sözcükler, birer satırla."],
  description: [
    "Short explanations of the words in PhoeCord's wiki: Phoenix, proxy, loader, certificate, gate-only, safe mode, token, Gateway and more.",
    "Короткие объяснения слов из вики PhoeCord: Phoenix, прокси, загрузчик, сертификат, запуск только с обходом, безопасный режим, токен и другие.",
    "PhoeCord wiki'sindeki sözcüklerin kısa açıklamaları: Phoenix, proxy, yükleyici, sertifika, gate-only, güvenli mod, token, Gateway ve diğerleri.",
  ],
  sections: [
    { id: "glossary", title: ["Words", "Слова", "Sözcükler"], blocks: [
        { table: {
          head: [[
            "Term",
            "Термин",
            "Terim",
          ], [
            "Meaning",
            "Значение",
            "Anlamı",
          ]],
          rows: [
            ["Phoenix", [
              "Discord's new native desktop client (Rust, GPUI)",
              "Новый нативный клиент Discord для компьютера (Rust, GPUI)",
              "Discord'un yeni yerel masaüstü istemcisi (Rust, GPUI)",
            ]],
            [[
              "Electron client",
              "Electron-клиент",
              "Electron istemcisi",
            ], [
              "Today's Discord Stable, PTB and Canary",
              "Нынешние Discord Stable, PTB и Canary",
              "Bugünkü Discord Stable, PTB ve Canary",
            ]],
            ["CA", [
              "Certificate authority: here, PhoeCord's own, local and limited to Discord's domains",
              "Центр сертификации: здесь собственный, локальный PhoeCord, ограниченный доменами Discord",
              "Sertifika yetkilisi: burada PhoeCord'un kendi yetkilisi, yerel ve Discord'un alan adlarıyla sınırlı",
            ]],
            [[
              "Proxy",
              "Прокси",
              "Proxy",
            ], [
              "The local program that sits between your client and Discord",
              "Локальная программа между вашим клиентом и Discord",
              "İstemcin ile Discord arasında duran yerel program",
            ]],
            [[
              "Loader",
              "Загрузчик",
              "Yükleyici (loader)",
            ], [
              "The in-process part of the UI layer: `version.dll` on Windows, `libphoecord_loader.so` on Linux, `libphoecord_loader.dylib` on macOS",
              "Часть UI-слоя внутри процесса: `version.dll` в Windows, `libphoecord_loader.so` в Linux, `libphoecord_loader.dylib` в macOS",
              "Arayüz katmanının süreç içinde çalışan kısmı: Windows'ta `version.dll`, Linux'ta `libphoecord_loader.so`, macOS'ta `libphoecord_loader.dylib`",
            ]],
            [[
              "Transport",
              "Транспорт",
              "Taşıma (transport)",
            ], [
              "How PhoeCord reaches traffic: through the proxy or in-process",
              "Способ, которым PhoeCord достаёт трафик: через прокси или внутри процесса",
              "PhoeCord'un trafiğe nasıl ulaştığı: proxy üzerinden veya süreç içinde",
            ]],
            [[
              "Signature",
              "Сигнатура",
              "İmza (signature)",
            ], [
              "A byte pattern that finds a function in a given Phoenix build (the `signatures/` tables; the 2.0.x builds need none)",
              "Байтовый шаблон, находящий функцию в конкретной сборке Phoenix (таблицы `signatures/`; сборкам 2.0.x они не нужны)",
              "Belirli bir Phoenix sürümünde bir işlevi bulan bayt örüntüsü (`signatures/` tabloları; 2.0.x sürümlerinde gerekmez)",
            ]],
            [[
              "Locator",
              "Локатор",
              "Bulucu (locator)",
            ], [
              "Code that finds a function in a Phoenix build from the client's own code (structurally), so no per-build table is needed",
              "Код, который находит функцию в сборке Phoenix по коду самого клиента (структурно), без таблицы для каждой сборки",
              "Bir Phoenix sürümündeki işlevi istemcinin kendi kodundan (yapısal olarak) bulan kod; böylece her sürüm için ayrı tablo gerekmez",
            ]],
            [[
              "Gate-only",
              "Только обход (gate-only)",
              "Gate-only",
            ], [
              "Phoenix started without plugins or hooks, on a build PhoeCord does not support yet",
              "Phoenix, запущенный без плагинов и хуков, на сборке, которую PhoeCord пока не поддерживает",
              "PhoeCord'un henüz desteklemediği bir sürümde, eklentisiz ve hook'suz başlatılan Phoenix",
            ]],
            ["Gateway", [
              "Discord's real-time WebSocket connection",
              "Постоянное WebSocket-соединение Discord",
              "Discord'un gerçek zamanlı WebSocket bağlantısı",
            ]],
            ["REST", [
              "Discord's HTTP API",
              "HTTP API Discord",
              "Discord'un HTTP API'si",
            ]],
            [[
              "Verdict",
              "Вердикт",
              "Karar (verdict)",
            ], [
              "A plugin's answer to an event: Pass, Changed, Drop, Reply",
              "Ответ плагина на событие: Pass, Changed, Drop, Reply",
              "Bir eklentinin bir olaya yanıtı: Pass, Changed, Drop, Reply",
            ]],
            [[
              "Right",
              "Право (right)",
              "İzin (right)",
            ], [
              "A permission a WASM plugin declares in `plugin.toml`",
              "Разрешение, которое WASM-плагин объявляет в `plugin.toml`",
              "Bir WASM eklentisinin `plugin.toml` dosyasında bildirdiği yetki",
            ]],
            ["WIT / WASM", [
              "The interface language and binary format of third-party plugins",
              "Язык интерфейсов и бинарный формат сторонних плагинов",
              "Üçüncü taraf eklentilerin arayüz dili ve ikili biçimi",
            ]],
            [["Safe mode", "Безопасный режим", "Güvenli mod"], [
              "One start of Discord with every plugin off, after it crashed twice in a row (since 1.6.0)",
              "Один запуск Discord со всеми выключенными плагинами после двух сбоев подряд (с 1.6.0)",
              "Discord art arda iki kez çöktükten sonra bütün eklentiler kapalı bir başlatma (1.6.0'dan beri)",
            ]],
            [["Token", "Токен", "Token"], [
              "The secret that keeps you signed in to Discord. Whoever has it has your account: never give it to anybody",
              "Секрет, благодаря которому вы остаётесь в аккаунте Discord. У кого он есть, у того и аккаунт: никому его не давайте",
              "Discord'da oturumunu açık tutan gizli bilgi. Ona sahip olan hesabına sahiptir: kimseye verme",
            ]],
            [["Plugin id", "id плагина", "Eklenti id'si"], [
              "A plugin's name in small letters with underscores, for commands and `config.toml`: `message_logger`",
              "Имя плагина маленькими буквами с подчёркиваниями, для команд и `config.toml`: `message_logger`",
              "Eklentinin komutlarda ve `config.toml` içinde kullanılan, küçük harfli ve alt çizgili adı: `message_logger`",
            ]],
            [["Element ID", "ID элемента", "Öğe ID'si"], [
              "The name Discord gives a part of its window, for example `#sidebar-nav`. Themes and Quick CSS use it",
              "Имя, которое Discord даёт части своего окна, например `#sidebar-nav`. Его используют темы и быстрый CSS",
              "Discord'un penceresinin bir bölümüne verdiği ad, örneğin `#sidebar-nav`. Temalar ve hızlı CSS bunu kullanır",
            ]],
          ],
        } },
    ] },
  ],
};
