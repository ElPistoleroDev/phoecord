import { DOCS, REPO, type TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "development",
  group: "developers",
  title: ["Building and contributing", "Сборка и участие", "Derlemek ve katkıda bulunmak"],
  lead: [
    "How to build PhoeCord yourself, how to help, and how a release is made.",
    "Как собрать PhoeCord самому, как помочь проекту и как делается релиз.",
    "PhoeCord'u kendin nasıl derlersin, nasıl yardım edersin ve bir sürüm nasıl yapılır.",
  ],
  description: [
    "Building PhoeCord from source, also on an Intel Mac, how to contribute and who decides what, and the steps of a signed release.",
    "Сборка PhoeCord из исходников, в том числе на Intel Mac, как участвовать в проекте и кто что решает, и шаги подписанного релиза.",
    "PhoeCord'u kaynak koddan derlemek (Intel işlemcili Mac'te de), nasıl katkıda bulunulur, kim neye karar verir ve imzalı bir sürümün adımları.",
  ],
  sections: [
    { id: "build", title: ["Building from source", "Сборка из исходников", "Kaynak koddan derleme"], blocks: [
        { code: [
          "git clone https://github.com/nanda070/phoecord && cd phoecord\ncargo run                       # Rust 1.88+\nbash scripts/check.sh           # all checks\n# Windows: powershell -File scripts/check.ps1",
          "git clone https://github.com/nanda070/phoecord && cd phoecord\ncargo run                       # Rust 1.88+\nbash scripts/check.sh           # все проверки\n# Windows: powershell -File scripts/check.ps1",
          "git clone https://github.com/nanda070/phoecord && cd phoecord\ncargo run                       # Rust 1.88+\nbash scripts/check.sh           # bütün denetimler\n# Windows: powershell -File scripts/check.ps1",
        ] },
        { p: [
          "**Intel Mac:** releases since 0.10.1 have no Intel build. Build it yourself with the commands above; the `x86_64-apple-darwin` target still compiles.",
          "**Intel Mac:** в релизах с 0.10.1 нет сборки для Intel. Соберите сами командами выше; цель `x86_64-apple-darwin` по-прежнему компилируется.",
          "**Intel işlemcili Mac:** 0.10.1'den beri sürümlerde Intel derlemesi yok. Yukarıdaki komutlarla kendin derle; `x86_64-apple-darwin` hedefi hâlâ derleniyor.",
        ] },
        { p: [
          "The website is an Astro project in `site/`: `npm ci`, `npm test`, `npm run build` there.",
          "Сайт это проект Astro в `site/`: там `npm ci`, `npm test`, `npm run build`.",
          "Web sitesi `site/` klasöründeki bir Astro projesi: orada `npm ci`, `npm test`, `npm run build`.",
        ] },
    ] },
    { id: "contributing", title: ["Contributing", "Как участвовать", "Katkıda bulunmak"], blocks: [
        { ul: [
          [
            `Work through branches and pull requests: [CONTRIBUTING.md](${REPO}/blob/main/CONTRIBUTING.md). Plugins, tests, fixtures, docs and research are open to everyone.`,
            `Работайте через ветки и pull request'ы: [CONTRIBUTING.md](${REPO}/blob/main/CONTRIBUTING.md). Плагины, тесты, фикстуры, документация и исследования открыты для всех.`,
            `Dallar ve pull request'lerle çalış: [CONTRIBUTING.md](${REPO}/blob/main/CONTRIBUTING.md). Eklentiler, testler, test verileri, belgeler ve araştırma herkese açık.`,
          ],
          [
            "Every pull request is assigned to Nanda070 and goes through their review. Changes to the CA, TLS, trust stores, the proxy and the loader always need the owner's review.",
            "Каждый pull request назначается на Nanda070 и проходит его проверку. Изменения в CA, TLS, хранилищах доверия, прокси и загрузчике всегда требуют проверки владельца.",
            "Her pull request Nanda070'e atanır ve onun incelemesinden geçer. CA, TLS, güven depoları, proxy ve yükleyicideki değişiklikler her zaman proje sahibinin incelemesini gerektirir.",
          ],
          [
            `Disputed technical questions are decided by the project lead and recorded as a ruling in [DECISIONS.md](${DOCS}/DECISIONS.md).`,
            `Спорные технические вопросы решает руководитель проекта и записывает как решение в [DECISIONS.md](${DOCS}/DECISIONS.md).`,
            `Tartışmalı teknik konularda kararı proje lideri verir ve karar [DECISIONS.md](${DOCS}/DECISIONS.md) dosyasına yazılır.`,
          ],
          [
            `Bugs and ideas: [Issues](${REPO}/issues). Vulnerabilities and leaks: privately only.`,
            `Ошибки и идеи: [Issues](${REPO}/issues). Уязвимости и утечки: только приватно.`,
            `Hatalar ve fikirler: [Issues](${REPO}/issues). Güvenlik açıkları ve sızıntılar: yalnızca özel olarak.`,
          ],
          [
            `Rules for people and AI agents: [AGENTS.md](${DOCS}/AGENTS.md).`,
            `Правила для людей и ИИ-агентов: [AGENTS.md](${DOCS}/AGENTS.md).`,
            `İnsanlar ve yapay zekâ ajanları için kurallar: [AGENTS.md](${DOCS}/AGENTS.md).`,
          ],
        ] },
    ] },
    { id: "releases", title: ["How releases work", "Как устроены релизы", "Sürümler nasıl yapılır"], blocks: [
        { ol: [
          [
            "The version goes up in `[workspace.package]` in `Cargo.toml`, `docs/CHANGELOG.md` gets a `## [<version>]` section and `docs/releases/<version>.md` a short summary for the release notes.",
            "Версия повышается в `[workspace.package]` в `Cargo.toml`, в `docs/CHANGELOG.md` появляется раздел `## [<версия>]`, а в `docs/releases/<версия>.md` короткое описание для релиза.",
            "`Cargo.toml` dosyasındaki `[workspace.package]` bölümünde sürüm yükseltilir, `docs/CHANGELOG.md` dosyasına bir `## [<version>]` bölümü, `docs/releases/<version>.md` dosyasına da sürüm notları için kısa bir özet yazılır.",
          ],
          [
            "A tag `v<version>` is pushed. A tag with a `-` (for example `v0.5.0-rc.1`) is a prerelease. Contributors never push `v*` tags.",
            "Ставится тег `v<версия>`. Тег с `-` (например, `v0.5.0-rc.1`) считается пре-релизом. Участники теги `v*` не пушат.",
            "`v<version>` etiketi gönderilir. İçinde `-` olan etiket (örneğin `v0.5.0-rc.1`) ön sürümdür. Katkıda bulunanlar asla `v*` etiketi göndermez.",
          ],
          [
            "CI builds the CLI for Linux, Windows and macOS (Apple Silicon only since 0.10.1), the loader and the installers (`.exe`, `.dmg`, `.deb`, `.rpm`), writes one `SHA256SUMS` and leaves a **draft** release.",
            "CI собирает CLI для Linux, Windows и macOS (с 0.10.1 только Apple Silicon), загрузчик и установщики (`.exe`, `.dmg`, `.deb`, `.rpm`), пишет один `SHA256SUMS` и оставляет **черновик** релиза.",
            "CI; Linux, Windows ve macOS için komut satırı aracını (0.10.1'den beri yalnızca Apple Silicon), yükleyiciyi ve kurulum dosyalarını (`.exe`, `.dmg`, `.deb`, `.rpm`) derler, tek bir `SHA256SUMS` yazar ve **taslak** bir sürüm bırakır.",
          ],
          [
            "`scripts/sign-release.ps1 -Tag v<version>` verifies every file, signs `SHA256SUMS` with the offline minisign key, uploads `SHA256SUMS.minisig` and publishes.",
            "`scripts/sign-release.ps1 -Tag v<версия>` проверяет каждый файл, подписывает `SHA256SUMS` офлайн-ключом minisign, загружает `SHA256SUMS.minisig` и публикует.",
            "`scripts/sign-release.ps1 -Tag v<version>` her dosyayı doğrular, `SHA256SUMS` dosyasını çevrimdışı minisign anahtarıyla imzalar, `SHA256SUMS.minisig` dosyasını yükler ve sürümü yayımlar.",
          ],
          [
            "Publishing a release posts a short update to the community Discord with what changed and the download link.",
            "При публикации релиза в Discord сообщества уходит короткое обновление: что изменилось и ссылка на скачивание.",
            "Sürüm yayımlanınca topluluk Discord'una nelerin değiştiğini ve indirme bağlantısını içeren kısa bir mesaj gönderilir.",
          ],
          [
            "Installed copies look for a release at most once an hour, download it and install it at the next start through PhoeCord or its shortcut (the background proxy also installs it once Discord is closed).",
            "Установленные копии проверяют новый релиз не чаще раза в час, скачивают его и ставят при следующем запуске через PhoeCord или его ярлык (фоновый прокси тоже ставит его, когда Discord закрыт).",
            "Kurulu PhoeCord en fazla saatte bir yeni sürüm arar, onu indirir ve PhoeCord'un veya kısayolunun bir sonraki başlatılışında kurar (Discord kapandıktan sonra arka plandaki proxy de kurar).",
          ],
        ] },
    ] },
  ],
};
