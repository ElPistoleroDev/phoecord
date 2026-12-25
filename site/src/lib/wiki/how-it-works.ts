import { DOCS, REPO, type TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "how-it-works",
  group: "inside",
  title: ["How it works", "Как это работает", "Nasıl çalışır"],
  lead: [
    "The two layers of PhoeCord, for the curious. You do not need this to use it.",
    "Два слоя PhoeCord, для любопытных. Чтобы им пользоваться, это знать не нужно.",
    "PhoeCord'un iki katmanı, merak edenler için. Kullanmak için bunu bilmen gerekmez.",
  ],
  description: [
    "How PhoeCord works inside: the local proxy that carries Discord's traffic, the loader inside Discord Phoenix, the plugin chain and third-party plugins.",
    "Как PhoeCord устроен внутри: локальный прокси с трафиком Discord, загрузчик внутри Discord Phoenix, цепочка плагинов и сторонние плагины.",
    "PhoeCord içeride nasıl çalışır: Discord trafiğini taşıyan yerel proxy, Discord Phoenix'in içindeki yükleyici, eklenti zinciri, üçüncü taraf eklentiler.",
  ],
  sections: [
    { id: "how-it-works", title: ["The network layer", "Сетевой слой", "Ağ katmanı"], blocks: [
        { p: [
          "`phoecord launch` starts a local proxy on `127.0.0.1` and starts Discord pointed at it (`--proxy-server`). Discord's API and Gateway connections are terminated by the proxy with a certificate from PhoeCord's local CA, handed to the plugin chain as typed events, and re-encoded. Everything else (CDN, media, voice, other sites) goes through a plain tunnel.",
          "`phoecord launch` запускает локальный прокси на `127.0.0.1` и стартует Discord, направленный на него (`--proxy-server`). API- и Gateway-соединения Discord прокси завершает сам с сертификатом локального CA PhoeCord, передаёт цепочке плагинов как типизированные события и кодирует обратно. Всё остальное (CDN, медиа, голос, другие сайты) идёт через обычный туннель.",
          "`phoecord launch`, `127.0.0.1` adresinde yerel bir proxy başlatır ve Discord'u ona yönlendirerek açar (`--proxy-server`). Discord'un API ve Gateway bağlantıları PhoeCord'un yerel CA'sından bir sertifikayla proxy'de sonlanır, türü belli olaylar olarak eklenti zincirine verilir ve yeniden kodlanır. Geri kalan her şey (CDN, medya, ses, diğer siteler) düz bir tünelden geçer.",
        ] },
    ] },
    { id: "ui-layer", title: ["The layer inside Discord", "Слой внутри Discord", "Discord'un içindeki katman"], blocks: [
        { p: [
          "On Windows `phoecord launch` starts Phoenix and injects the loader (`version.dll` from PhoeCord's `loader` folder), which hooks Phoenix's own functions. On the 2.0.x builds every target is found structurally from the client's own code, with no signature table. The network stays with the proxy: the loader can also run the whole chain **in-process**, but the 2.0.x builds stream Discord's answers, which it does not read, so they start through the proxy. On a build where PhoeCord cannot find its hooks, Phoenix starts gate-only, without plugins, until a PhoeCord update supports it. On Linux the loader is a shared object (`libphoecord_loader.so`) started with `LD_PRELOAD`; it hooks the UI there, and the network stays with the proxy. On macOS (Apple Silicon) `phoecord launch` starts a re-signed copy of Phoenix with `libphoecord_loader.dylib`; the network stays with the proxy there too.",
          "В Windows `phoecord launch` запускает Phoenix и внедряет загрузчик (`version.dll` из папки `loader` PhoeCord), который перехватывает функции самого Phoenix. На сборках 2.0.x каждая цель находится структурно, по коду клиента, без таблицы сигнатур. Сеть остаётся за прокси: загрузчик умеет выполнять всю цепочку и **внутри процесса**, но сборки 2.0.x получают ответы Discord потоком, а его он не читает, поэтому они запускаются через прокси. На сборке, где PhoeCord не находит свои хуки, Phoenix запускается только с обходом, без плагинов, пока обновление PhoeCord её не поддержит. В Linux загрузчик это разделяемая библиотека (`libphoecord_loader.so`), которая подгружается через `LD_PRELOAD`; она перехватывает там UI, а сеть остаётся за прокси. В macOS (Apple Silicon) `phoecord launch` запускает переподписанную копию Phoenix с `libphoecord_loader.dylib`; сеть и там остаётся за прокси.",
          "Windows'ta `phoecord launch`, Phoenix'i başlatır ve yükleyiciyi (PhoeCord'un `loader` klasöründeki `version.dll`) içine enjekte eder; yükleyici Phoenix'in kendi işlevlerine hook koyar. 2.0.x sürümlerinde her hedef, imza tablosu olmadan, istemcinin kendi kodundan yapısal olarak bulunur. Ağ proxy'de kalır: yükleyici bütün zinciri **süreç içinde** de çalıştırabilir, ama 2.0.x sürümleri Discord'un yanıtlarını akış olarak alır ve yükleyici bunları okumaz, bu yüzden proxy üzerinden başlarlar. PhoeCord'un hook'larını bulamadığı bir sürümde Phoenix, bir PhoeCord güncellemesi onu destekleyene kadar gate-only, yani eklentisiz başlar. Linux'ta yükleyici, `LD_PRELOAD` ile başlatılan bir paylaşılan nesnedir (`libphoecord_loader.so`); orada arayüze hook koyar, ağ proxy'de kalır. macOS'ta (Apple Silicon) `phoecord launch`, Phoenix'in yeniden imzalanmış bir kopyasını `libphoecord_loader.dylib` ile başlatır; ağ orada da proxy'de kalır.",
        ] },
    ] },
    { id: "plugin-chain", title: ["Plugins", "Плагины", "Eklentiler"], blocks: [
        { p: [
          "Each plugin subscribes to events (REST requests and responses, Gateway dispatches, outgoing frames, timers, message-menu clicks) and answers with a verdict: `Pass`, `Changed`, `Drop` or `Reply` (a local answer). Plugins can also call back into Discord as your client does (`Host::rest`) with a session header kept in memory only.",
          "Каждый плагин подписывается на события (REST-запросы и ответы, Gateway-события, исходящие кадры, таймеры, клики в меню сообщения) и отвечает вердиктом: `Pass`, `Changed`, `Drop` или `Reply` (локальный ответ). Плагины могут и сами обращаться к Discord, как ваш клиент (`Host::rest`), с заголовком сессии, который хранится только в памяти.",
          "Her eklenti olaylara abone olur (REST istekleri ve yanıtları, Gateway'den gelen olaylar, giden paketler, zamanlayıcılar, mesaj menüsü tıklamaları) ve bir kararla yanıt verir: `Pass`, `Changed`, `Drop` veya `Reply` (yerel yanıt). Eklentiler, yalnızca bellekte tutulan bir oturum başlığıyla, istemcinin yaptığı gibi Discord'a çağrı da yapabilir (`Host::rest`).",
        ] },
        { p: [
          "Built-in plugins are Rust crates (`phoecord-plugins`); third-party plugins are WASM components against `wit/phoecord.wit`, run with wasmtime in a sandbox, and are loaded, reloaded and unloaded without a restart. A broken new version leaves the old one running.",
          "Встроенные плагины это крейты Rust (`phoecord-plugins`); сторонние это WASM-компоненты по `wit/phoecord.wit`, работают под wasmtime в песочнице и загружаются, перезагружаются и выгружаются без перезапуска. Сломанная новая версия оставляет работать старую.",
          "Yerleşik eklentiler Rust ile yazılır (`phoecord-plugins`); üçüncü taraf eklentiler `wit/phoecord.wit` arayüzüne göre yazılan WASM bileşenleridir, wasmtime ile korumalı alanda çalışır ve yeniden başlatmadan yüklenir, yenilenir ve kaldırılır. Bozuk bir yeni sürüm gelirse eskisi çalışmaya devam eder.",
        ] },
    ] },
    { id: "crates", title: ["The parts of the code", "Части кода", "Kodun bölümleri"], blocks: [
        { p: [
          `\`phoecord-core\` (config, API types), \`phoecord-proxy\` (TLS, codecs), \`phoecord-transport\`, \`phoecord-plugins\` (built-ins), \`phoecord-plugin-runtime\` (WASM), \`phoecord-plugin-sdk\` (+ macros), \`phoecord-loader\` (the in-process part), \`phoecord-sigs\` (the locators), \`phoecord-installer\` and \`-installer-gui\`, \`phoecord-catalog\`, \`phoecord-i18n\`, \`phoecord-cli\`. Where every file lives: [CODE_MAP.md](${DOCS}/CODE_MAP.md); the design: [ARCHITECTURE.md](${DOCS}/ARCHITECTURE.md).`,
          `\`phoecord-core\` (конфиг, типы API), \`phoecord-proxy\` (TLS, кодеки), \`phoecord-transport\`, \`phoecord-plugins\` (встроенные), \`phoecord-plugin-runtime\` (WASM), \`phoecord-plugin-sdk\` (+ макросы), \`phoecord-loader\` (часть внутри процесса), \`phoecord-sigs\` (локаторы), \`phoecord-installer\` и \`-installer-gui\`, \`phoecord-catalog\`, \`phoecord-i18n\`, \`phoecord-cli\`. Где что лежит: [CODE_MAP.md](${DOCS}/CODE_MAP.md); устройство: [ARCHITECTURE.md](${DOCS}/ARCHITECTURE.md).`,
          `\`phoecord-core\` (yapılandırma, API türleri), \`phoecord-proxy\` (TLS, codec'ler), \`phoecord-transport\`, \`phoecord-plugins\` (yerleşik eklentiler), \`phoecord-plugin-runtime\` (WASM), \`phoecord-plugin-sdk\` (+ makrolar), \`phoecord-loader\` (süreç içi kısım), \`phoecord-sigs\` (bulucular), \`phoecord-installer\` ve \`-installer-gui\`, \`phoecord-catalog\`, \`phoecord-i18n\`, \`phoecord-cli\`. Her dosyanın yeri: [CODE_MAP.md](${DOCS}/CODE_MAP.md); tasarım: [ARCHITECTURE.md](${DOCS}/ARCHITECTURE.md).`,
        ] },
    ] },
  ],
};
