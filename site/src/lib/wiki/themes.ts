import { DOCS, REPO, type TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "themes",
  group: "use",
  title: ["Themes and looks", "Темы и внешний вид", "Temalar ve görünüm"],
  short: ["Themes", "Темы", "Temalar"],
  lead: [
    "Ready themes, themes from a link, your own CSS, icon packs, moving backgrounds, and what a theme file can hold. All of it is for Discord Phoenix.",
    "Готовые темы, темы по ссылке, свой CSS, наборы иконок, движущиеся фоны и что может быть в файле темы. Всё это для Discord Phoenix.",
    "Hazır temalar, bağlantıdan temalar, kendi CSS'in, simge paketleri, hareketli arka planlar ve bir tema dosyasında neler olabileceği. Hepsi Discord Phoenix içindir.",
  ],
  description: [
    "Themes for Discord Phoenix in PhoeCord: the built-in ones, installing from a link, Quick CSS, icon packs, animated backgrounds and the theme file format.",
    "Темы для Discord Phoenix в PhoeCord: встроенные, установка по ссылке, быстрый CSS, наборы иконок, анимированный фон и формат файла темы.",
    "PhoeCord ile Discord Phoenix temaları: yerleşik temalar, bağlantıdan kurma, hızlı CSS, simge paketleri, hareketli arka planlar ve tema dosyasının biçimi.",
  ],
  sections: [
    {
      id: "themes",
      title: ["Picking a theme", "Выбрать тему", "Tema seçmek"],
      blocks: [
        { p: [
          "Click a theme on the **{phoenix-sidebar-themes}** page in Discord's settings, or press apply on the window's **{gui-tab-themes}** tab. It is on at once, without a restart. Set Discord's own appearance to Dark or Light: a Nitro colour theme paints over PhoeCord's.",
          "Щёлкните тему на странице **{phoenix-sidebar-themes}** в настройках Discord или примените её на вкладке **{gui-tab-themes}** в окне. Она включается сразу, без перезапуска. В оформлении самого Discord выберите тёмную или светлую тему: цветная тема Nitro закрашивает тему PhoeCord.",
          "Discord ayarlarındaki **{phoenix-sidebar-themes}** sayfasında bir temaya tıkla veya penceredeki **{gui-tab-themes}** sekmesinde uygula. Yeniden başlatmadan hemen açılır. Discord'un kendi görünümünü Koyu veya Açık yap: Nitro renk teması PhoeCord temasının üstünü boyar.",
        ] },
        { p: ["Step by step: [Themes and your own CSS](/guides/themes-and-quick-css).", "По шагам: [Темы и свой CSS](/guides/themes-and-quick-css).", "Adım adım: [Temalar ve kendi CSS'in](/guides/themes-and-quick-css)."] },
      ],
    },
    {
      id: "built-in",
      title: ["Built-in themes", "Встроенные темы", "Yerleşik temalar"],
      blocks: [
        { table: {
          head: [["Theme", "Тема", "Tema"], ["What it is", "Какая она", "Nasıl"]],
          rows: [
            ["Discord (default)", ["Changes nothing: Discord's own colours", "Ничего не меняет: цвета самого Discord", "Hiçbir şeyi değiştirmez: Discord'un kendi renkleri"]],
            ["Discord Light", ["A light palette", "Светлая палитра", "Açık bir palet"]],
            ["High Contrast", ["Black surfaces, every text colour at least 7:1 against them", "Чёрные поверхности, контраст любого текста не ниже 7:1", "Siyah yüzeyler, her metin rengi en az 7:1 karşıtlıkta"]],
            ["Midnight", ["By refact0r (MIT). Colours and layout: rounded islands, a small user panel, dots for the window buttons", "Автор refact0r (MIT). Цвета и расположение: скруглённые острова, маленькая панель пользователя, точки вместо кнопок окна", "refact0r'dan (MIT). Renkler ve yerleşim: yuvarlak adalar, küçük kullanıcı paneli, pencere düğmeleri yerine noktalar"]],
            ["ClearVision", ["By the ClearVision Team (Apache-2.0). See-through panels over its blue picture, which is loaded from a link", "Автор ClearVision Team (Apache-2.0). Прозрачные панели поверх синей картинки, она загружается по ссылке", "ClearVision Team'den (Apache-2.0). Bağlantıdan yüklenen mavi resmin üstünde saydam paneller"]],
            ["system24", ["By refact0r (MIT). Looks like a terminal: square panels, thin lines, the DM Mono font", "Автор refact0r (MIT). Похожа на терминал: прямые углы, тонкие линии, шрифт DM Mono", "refact0r'dan (MIT). Terminal gibi: köşeli paneller, ince çizgiler, DM Mono yazı tipi"]],
            ["Catppuccin: Latte, Frappé, Macchiato, Mocha", ["The four Catppuccin palettes (MIT), colours only", "Четыре палитры Catppuccin (MIT), только цвета", "Catppuccin'in dört paleti (MIT), yalnızca renkler"]],
            ["Cyberpunk", ["PhoeCord's own: neon red lines, cyan text, yellow marks, cut corners", "Собственная тема PhoeCord: неоново-красные линии, голубой текст, жёлтые выделения, срезанные углы", "PhoeCord'un kendisinin: neon kırmızı çizgiler, camgöbeği metin, sarı vurgular, kesik köşeler"]],
            ["Modern Glass, Modern Glass Light", ["PhoeCord's own: one flat base, a rounded chat, a floating panel. Use the light one with Discord's Light", "Собственные темы PhoeCord: ровная основа, скруглённый чат, парящая панель. Светлую включайте со светлой темой Discord", "PhoeCord'un kendisinin: düz bir taban, yuvarlak sohbet, yüzen panel. Açık olanı Discord'un Açık görünümüyle kullan"]],
            ["Dark Matter", ["By Tropical and Hammock (MIT). Dark blue-black with an ice blue accent", "Авторы Tropical и Hammock (MIT). Сине-чёрная с ледяным голубым акцентом", "Tropical ve Hammock'tan (MIT). Koyu mavi-siyah, buz mavisi vurgu"]],
            ["Discord+", ["By PlusInsta (MIT). Plum panels with round corners over a sunset picture from a link", "Автор PlusInsta (MIT). Сливовые панели со скруглениями поверх заката, картинка по ссылке", "PlusInsta'dan (MIT). Bağlantıdan gelen gün batımı resminin üstünde yuvarlak köşeli mor paneller"]],
            ["NotAnotherAnimeTheme", ["By puckzxz (Unlicense). One dark shade over the window and a green accent, without the original's pictures", "Автор puckzxz (Unlicense). Один тёмный тон на всё окно и зелёный акцент, без картинок оригинала", "puckzxz'dan (Unlicense). Bütün pencerede tek koyu ton ve yeşil vurgu, asıl temanın resimleri olmadan"]],
          ],
        } },
        { p: [
          "An update of PhoeCord also updates these themes. One you edited is left alone, and one you deleted stays deleted; **{phoenix-themes-load-missing}** brings it back.",
          "Вместе с PhoeCord обновляются и эти темы. Изменённую вами тему он не трогает, удалённая остаётся удалённой, а вернуть её можно кнопкой **{phoenix-themes-load-missing}**.",
          "PhoeCord güncellenince bu temalar da güncellenir. Düzenlediğine dokunulmaz, sildiğin silinmiş kalır; **{phoenix-themes-load-missing}** onu geri getirir.",
        ] },
      ],
    },
    {
      id: "from-link",
      title: ["A theme from a link", "Тема по ссылке", "Bağlantıdan tema"],
      blocks: [
        { p: [
          "Paste an `https` link to a PhoeCord theme (.toml) or to a Vencord or BetterDiscord theme (.css): on the **{phoenix-sidebar-themes}** page, in the window, or with `phoecord theme install`. A link to the file's page on GitHub or to a gist works too. First you see its name, author and size and what cannot be carried over; nothing is saved until you agree.",
          "Вставьте ссылку `https` на тему PhoeCord (.toml) или на тему Vencord или BetterDiscord (.css): на странице **{phoenix-sidebar-themes}**, в окне или командой `phoecord theme install`. Подойдёт и ссылка на страницу файла на GitHub или на gist. Сначала видно имя, автора, размер и то, что перенести нельзя; пока вы не согласитесь, ничего не сохраняется.",
          "Bir PhoeCord temasının (.toml) veya bir Vencord ya da BetterDiscord temasının (.css) `https` bağlantısını yapıştır: **{phoenix-sidebar-themes}** sayfasında, pencerede veya `phoecord theme install` ile. Dosyanın GitHub sayfasının veya bir gist'in bağlantısı da olur. Önce adını, yazarını, boyutunu ve nelerin aktarılamadığını görürsün; sen onaylayana kadar bir şey kaydedilmez.",
        ] },
        { ul: [
          [
            "**From a CSS theme only the colours come over** (its colour variables). Layout, fonts and pictures belong to the web Discord and have nothing to act on here.",
            "**Из темы CSS переходят только цвета** (её цветовые переменные). Расположение, шрифты и картинки сделаны для веб-версии Discord, здесь им не на что действовать.",
            "**Bir CSS temasından yalnızca renkler gelir** (renk değişkenleri). Yerleşim, yazı tipleri ve resimler web Discord'u içindir, burada etki edecekleri bir şey yoktur.",
          ],
          [
            "**Updates:** **{phoenix-themes-linked-check}** fetches the theme again. It updates by itself, once a day, only if you switch that on. A theme you edited is never overwritten by itself.",
            "**Обновления:** **{phoenix-themes-linked-check}** скачивает тему заново. Сама, раз в день, она обновляется, только если вы это включите. Изменённую вами тему само обновление не перезаписывает.",
            "**Güncellemeler:** **{phoenix-themes-linked-check}** temayı yeniden indirir. Günde bir kez kendiliğinden güncellenmesi için bunu açman gerekir. Düzenlediğin bir temanın üstüne kendiliğinden yazılmaz.",
          ],
          [
            "**Limits:** `https` only, 2 MB, 30 seconds, at most four redirects, and no addresses in your own network.",
            "**Ограничения:** только `https`, 2 МБ, 30 секунд, не больше четырёх перенаправлений и никаких адресов вашей домашней сети.",
            "**Sınırlar:** yalnızca `https`, 2 MB, 30 saniye, en çok dört yönlendirme ve kendi ağındaki adresler olmaz.",
          ],
        ] },
      ],
    },
    {
      id: "schedule",
      title: "{phoenix-themes-schedule-title}",
      blocks: [
        { p: [
          "PhoeCord can switch between two themes by itself: **{phoenix-themes-schedule-time}** (the day starts at 07:00 and the night at 20:00 until you change it) or **{phoenix-themes-schedule-system}**, which follows Windows' own light and dark mode and exists only there. Switch it off and the theme you picked before comes back.",
          "PhoeCord умеет сам переключать две темы: **{phoenix-themes-schedule-time}** (день начинается в 07:00, ночь в 20:00, пока вы не измените) или **{phoenix-themes-schedule-system}**, вслед за светлым и тёмным режимом Windows, и только там. Выключите, и вернётся тема, которую вы выбирали раньше.",
          "PhoeCord iki tema arasında kendiliğinden geçebilir: **{phoenix-themes-schedule-time}** (sen değiştirene kadar gündüz 07:00'de, gece 20:00'de başlar) veya Windows'un açık ve koyu modunu izleyen ve yalnızca orada olan **{phoenix-themes-schedule-system}**. Kapatınca daha önce seçtiğin tema geri gelir.",
        ] },
      ],
    },
    {
      id: "quick-css",
      title: "{phoenix-quick-css-title}",
      blocks: [
        { p: [
          "Your own rules on top of any theme. Write them on the **{phoenix-sidebar-themes}** page or in the file `quick.css` beside `config.toml`; a saved change is on screen within two seconds. A mistake leaves out only its own rule, and the page names the line.",
          "Свои правила поверх любой темы. Пишите их на странице **{phoenix-sidebar-themes}** или в файле `quick.css` рядом с `config.toml`; сохранённое видно через две секунды. Из-за ошибки пропускается только само правило, а страница называет строку.",
          "Her temanın üstüne kendi kuralların. Bunları **{phoenix-sidebar-themes}** sayfasında veya `config.toml` yanındaki `quick.css` dosyasında yaz; kaydettiğin değişiklik iki saniye içinde ekrandadır. Bir hata yalnızca kendi kuralını düşürür ve sayfa satırını söyler.",
        ] },
        { code: "#sidebar-nav { border-radius: 16px; }\n#sidebar-nav:hover { border-color: #46aec5; }\n:root { --text-default: #e8e8f0; }" },
        { ul: [
          [
            `It is not the CSS of Vencord themes: Phoenix is not a web page and has no classes. Rules name the parts of Discord by their IDs, and only some properties exist. All of them: [element rules](${DOCS}/element-rules.md) (in English).`,
            `Это не CSS тем Vencord: Phoenix не веб-страница, классов в нём нет. Правила называют части Discord по их ID, и есть только часть свойств. Полный список: [правила элементов](${DOCS}/element-rules.md) (на английском).`,
            `Bu, Vencord temalarının CSS'i değildir: Phoenix bir web sayfası değildir ve sınıfları yoktur. Kurallar Discord'un bölümlerini ID'leriyle adlandırır ve özelliklerin yalnızca bir kısmı vardır. Hepsi: [öğe kuralları](${DOCS}/element-rules.md) (İngilizce).`,
          ],
          [
            "To find an ID: `phoecord theme elements on`, use Discord a little, then `phoecord theme elements dump`.",
            "Как найти ID: `phoecord theme elements on`, немного попользуйтесь Discord, затем `phoecord theme elements dump`.",
            "Bir ID bulmak için: `phoecord theme elements on`, Discord'u biraz kullan, sonra `phoecord theme elements dump`.",
          ],
          [
            "Hid too much? `phoecord theme quick-css off` in a terminal switches your rules off and keeps the file.",
            "Спрятали лишнее? `phoecord theme quick-css off` в терминале выключит правила, файл останется.",
            "Fazlasını mı gizledin? Terminalde `phoecord theme quick-css off` kurallarını kapatır, dosya kalır.",
          ],
          [
            "The file can be up to 256 KB, the field on the page takes 16 KB. On Linux and macOS a few rules do nothing yet: hover styles PhoeCord has to make itself, `::before`, `::after` and fonts from files.",
            "Файл может быть до 256 КБ, поле на странице вмещает 16 КБ. На Linux и macOS несколько правил пока не действуют: стили наведения, которые PhoeCord создаёт сам, `::before`, `::after` и шрифты из файлов.",
            "Dosya en çok 256 KB olabilir, sayfadaki alan 16 KB alır. Linux ve macOS'ta birkaç kural henüz bir şey yapmaz: PhoeCord'un kendisinin oluşturduğu üzerine gelme stilleri, `::before`, `::after` ve dosyadan yazı tipleri.",
          ],
        ] },
      ],
    },
    {
      id: "icon-packs",
      title: "{phoenix-icon-packs-title}",
      blocks: [
        { p: [
          "An icon pack draws Discord's icons its own way: a zip or folder with SVG files and a `manifest.json`. Install it on the **{phoenix-sidebar-themes}** page from a link or a file, or with `phoecord theme icons install`. One pack is in use at a time, and switching needs no restart. Windows and Linux.",
          "Набор иконок рисует значки Discord по-своему: это zip или папка с файлами SVG и `manifest.json`. Ставится на странице **{phoenix-sidebar-themes}** по ссылке или из файла либо командой `phoecord theme icons install`. Одновременно работает один набор, перезапуск при смене не нужен. Windows и Linux.",
          "Simge paketi Discord'un simgelerini kendi tarzında çizer: içinde SVG dosyaları ve bir `manifest.json` olan zip veya klasör. **{phoenix-sidebar-themes}** sayfasında bağlantıdan veya dosyadan ya da `phoecord theme icons install` ile kur. Aynı anda tek paket kullanılır, değiştirmek yeniden başlatma istemez. Windows ve Linux.",
        ] },
        { ul: [
          [
            "An icon the pack does not have stays Discord's own. Only the shape counts: Discord colours it like the text.",
            "Значок, которого нет в наборе, остаётся от Discord. Важна только форма: цвет Discord берёт от текста.",
            "Pakette olmayan simge Discord'unki olarak kalır. Yalnızca biçim önemlidir: Discord onu metin gibi renklendirir.",
          ],
          [
            "Limits: 8 MB for the zip and 64 KB for one SVG. Each file is checked, and one with pictures, scripts, text or links in it is left out.",
            "Ограничения: 8 МБ на zip и 64 КБ на один SVG. Каждый файл проверяется, и если в нём картинки, скрипты, текст или ссылки, он пропускается.",
            "Sınırlar: zip için 8 MB, tek SVG için 64 KB. Her dosya denetlenir; içinde resim, betik, metin veya bağlantı olan alınmaz.",
          ],
          [
            `How to make a pack: [themes.md](${DOCS}/plugins/themes.md) (in English).`,
            `Как сделать набор: [themes.md](${DOCS}/plugins/themes.md) (на английском).`,
            `Paket nasıl yapılır: [themes.md](${DOCS}/plugins/themes.md) (İngilizce).`,
          ],
        ] },
      ],
    },
    {
      id: "backgrounds",
      title: ["Backgrounds", "Фоны", "Arka planlar"],
      blocks: [
        { ul: [
          [
            "**A picture** belongs to a theme: `[background]` with `image`, a file (up to 32 MB: png, jpg, webp, gif, apng) or an `https` link. It shows only where the theme makes Discord's panels see-through. It cannot be blurred: use a picture that already is.",
            "**Картинка** относится к теме: `[background]` с `image`, файлом (до 32 МБ: png, jpg, webp, gif, apng) или ссылкой `https`. Она видна только там, где тема делает панели Discord прозрачными. Размыть её нельзя, берите уже размытую.",
            "**Resim** temaya aittir: `image` içeren `[background]`; bir dosya (en çok 32 MB: png, jpg, webp, gif, apng) veya `https` bağlantısı. Yalnızca temanın Discord panellerini saydam yaptığı yerde görünür. Bulanıklaştırılamaz: zaten bulanık bir resim kullan.",
          ],
          [
            "**{phoenix-themes-backdrop-title}** (Windows): **{phoenix-themes-backdrop-gradient}**, **{phoenix-themes-backdrop-waves}**, **{phoenix-themes-backdrop-stars}** or **{phoenix-themes-backdrop-aurora}** in your theme's colours, or a moving GIF, WebP or APNG file from the theme. The page sets the most frames a second (10 to 60, at first 30) and how solid the panels are (at first 65%). A Nitro colour theme of Discord's covers it: pick Discord's own Dark or Light.",
            "**{phoenix-themes-backdrop-title}** (Windows): **{phoenix-themes-backdrop-gradient}**, **{phoenix-themes-backdrop-waves}**, **{phoenix-themes-backdrop-stars}** или **{phoenix-themes-backdrop-aurora}** в цветах темы либо движущийся файл GIF, WebP или APNG из темы. На странице задаются предел кадров в секунду (от 10 до 60, сначала 30) и плотность панелей (сначала 65%). Цветная тема Discord из Nitro его закрывает: выберите обычную тёмную или светлую.",
            "**{phoenix-themes-backdrop-title}** (Windows): temanın renklerinde **{phoenix-themes-backdrop-gradient}**, **{phoenix-themes-backdrop-waves}**, **{phoenix-themes-backdrop-stars}** veya **{phoenix-themes-backdrop-aurora}** ya da temadan hareketli bir GIF, WebP veya APNG dosyası. Sayfada saniyedeki en çok kare (10 ile 60 arası, başta 30) ve panellerin doluluğu (başta %65) ayarlanır. Discord'un Nitro renk teması onu örter: Discord'un kendi Koyu veya Açık temasını seç.",
          ],
          [
            "**It stands still** while you use another program (you can change that), while Discord is minimized or covered, while a full-screen game runs, and when Windows shows no animations. Discord itself draws nothing more because of it.",
            "**Он замирает**, пока вы в другой программе (это можно изменить), пока Discord свёрнут или закрыт другим окном, пока идёт полноэкранная игра и когда в Windows отключены анимации. Сам Discord из-за него ничего лишнего не рисует.",
            "Başka bir program kullanırken (değiştirebilirsin), Discord simge durumundayken veya üstü kapalıyken, tam ekran oyun çalışırken ve Windows animasyon göstermezken **durur**. Discord bunun için fazladan bir şey çizmez.",
          ],
        ] },
      ],
    },
    {
      id: "theme-file",
      title: ["What is in a theme file", "Что внутри файла темы", "Tema dosyasında ne var"],
      blocks: [
        { p: [
          "A theme is a small TOML text file. The active one is `theme.toml` beside `config.toml`; the others are in the `themes` folder. While you edit the active file, Discord follows within two seconds.",
          "Тема это небольшой текстовый файл TOML. Действующая лежит в `theme.toml` рядом с `config.toml`, остальные в папке `themes`. Пока вы правите действующий файл, Discord меняется за две секунды.",
          "Tema küçük bir TOML metin dosyasıdır. Etkin olan `config.toml` yanındaki `theme.toml`, diğerleri `themes` klasöründedir. Etkin dosyayı düzenlerken Discord iki saniye içinde izler.",
        ] },
        { code: "name = \"My theme\"\nauthor = \"me\"\n\n[colors]\nbackground-base-lower = \"#16181d\"\ntext-default = \"hsl(0, 0%, 93%)\"\ntext-muted = \"#9a9aa6cc\"\nbackground-brand = \"#8c9eff\"\n\n[background]\nimage = \"picture.png\"\nfit = \"cover\"\n\n[elements]\ncss = '''\n#sidebar-nav { border-radius: 16px; }\n'''" },
        { table: {
          head: [["Part", "Часть", "Bölüm"], ["What it holds", "Что в ней", "İçeriği"]],
          rows: [
            ["`[colors]`", [`Discord's own colour names, 749 of them, and a colour for each: hex with or without alpha, \`rgb()\`, \`hsl()\`, \`oklch()\`, \`color-mix()\` or \`transparent\`. [The names](${REPO}/blob/main/crates/phoecord-loader/src/theme/tokens_data.txt)`, `Названия цветов самого Discord, их 749, и цвет для каждого: hex с прозрачностью или без, \`rgb()\`, \`hsl()\`, \`oklch()\`, \`color-mix()\` или \`transparent\`. [Названия](${REPO}/blob/main/crates/phoecord-loader/src/theme/tokens_data.txt)`, `Discord'un kendi renk adları (749 tane) ve her birine bir renk: saydamlıklı veya saydamlıksız hex, \`rgb()\`, \`hsl()\`, \`oklch()\`, \`color-mix()\` veya \`transparent\`. [Adlar](${REPO}/blob/main/crates/phoecord-loader/src/theme/tokens_data.txt)`]],
            ["`[background]`", ["A picture or an effect behind the window", "Картинка или эффект за окном", "Pencerenin arkasındaki resim veya efekt"]],
            ["`[elements]`", ["CSS rules, as in Quick CSS, or `file` with a path to them", "Правила CSS, как в быстром CSS, или `file` с путём к ним", "Hızlı CSS'teki gibi CSS kuralları veya onların yolunu veren `file`"]],
            ["`[remap]`", ["One colour drawn as another wherever Discord uses it, up to 256 (Windows)", "Один цвет вместо другого везде, где его рисует Discord, до 256 пар (Windows)", "Discord'un kullandığı her yerde bir rengin yerine başkası, en çok 256 (Windows)"]],
          ],
        } },
        { p: [
          `A wrong line is left out and named in \`loader.log\`, the rest still works. The whole format: [themes.md](${DOCS}/plugins/themes.md) (in English).`,
          `Неверная строка пропускается и называется в \`loader.log\`, остальное работает. Весь формат: [themes.md](${DOCS}/plugins/themes.md) (на английском).`,
          `Yanlış bir satır atlanır ve \`loader.log\` dosyasında yazılır, gerisi çalışır. Biçimin tamamı: [themes.md](${DOCS}/plugins/themes.md) (İngilizce).`,
        ] },
      ],
    },
    {
      id: "look-plugins",
      title: ["Plugins that change the look", "Плагины, которые меняют вид", "Görünümü değiştiren eklentiler"],
      blocks: [
        { p: [
          "[ClientTheme](/plugins/ClientTheme) tints Discord's greys with one colour, [RadialStatus](/plugins/RadialStatus) draws the status as a ring, [HorizontalServerList](/plugins/HorizontalServerList) moves the servers to the top or the bottom, [AppIcon](/plugins/AppIcon) changes the program's icon. More: [Look and window](/wiki/plugins#plugins-look).",
          "[ClientTheme](/plugins/ClientTheme) окрашивает серые тона Discord в один цвет, [RadialStatus](/plugins/RadialStatus) рисует статус кольцом, [HorizontalServerList](/plugins/HorizontalServerList) переносит серверы наверх или вниз, [AppIcon](/plugins/AppIcon) меняет значок программы. Ещё: [Внешний вид и окно](/wiki/plugins#plugins-look).",
          "[ClientTheme](/plugins/ClientTheme) Discord'un grilerini tek renkle boyar, [RadialStatus](/plugins/RadialStatus) durumu halka olarak çizer, [HorizontalServerList](/plugins/HorizontalServerList) sunucuları üste veya alta taşır, [AppIcon](/plugins/AppIcon) programın simgesini değiştirir. Daha fazlası: [Görünüm ve pencere](/wiki/plugins#plugins-look).",
        ] },
      ],
    },
  ],
};
