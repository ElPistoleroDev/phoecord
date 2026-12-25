import type { Guide } from "./types.ts";
import { MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";

// The app says "sen", so the site does too.
const DC = "https://discord.gg/dV3pVd2aDY";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

export const tr: Guide[] = [
  {
    slug: "vencord-for-discord-phoenix",
    title: "Discord Phoenix için Vencord",
    description: "Vencord, Discord Phoenix'te çalışmaz. Eklentilerini, ayarlarını ve temalarını PhoeCord'a nasıl taşırsın ve hangi Vencord eklentileri orada var?",
    lead: "Vencord'un kendisi Phoenix'te çalışmıyor. Eklentilerini, ayarlarını ve temalarını nasıl yanında götüreceğini ve nelerin eksik kalacağını burada bulabilirsin.",
    sections: [
      {
        title: "Vencord neden Phoenix'te çalışmıyor?",
        blocks: [
          { p: "Vencord, normal Discord uygulamasının JavaScript kodunu değiştirir. Phoenix ise Rust ile yazılmış, derlenmiş bir program. İçinde değiştirilecek JavaScript yok, bu yüzden Vencord'un tutunacağı bir yer de yok." },
          { p: "PhoeCord, Phoenix için yapılmış ayrı ve ücretsiz bir mod. Eklentileri baştan yazıldı ama adları Vencord'dakiyle aynı, ayarların çoğu da öyle. Taşınmanın kısa sürmesi bundan. PhoeCord'u Vencord ekibi yapmıyor." },
        ],
      },
      {
        title: "Eklentilerini ve ayarlarını taşı",
        howto: true,
        blocks: [
          { ol: [
            "[PhoeCord'u indir](/tr/download), kur ve penceresini aç.",
            "**{gui-tab-install}** sekmesinde **{gui-install-action}** düğmesine bas. Bilgisayarında henüz Phoenix yok mu? [Discord Phoenix nasıl kurulur](/tr/guides/get-discord-phoenix) sayfasına bak.",
            "**{gui-tab-plugins}** sekmesine geç ve **{gui-plugins-vencord}** düğmesine bas. PhoeCord; Vencord, Vesktop veya Equicord ayarlarını kendisi bulur. Bulamazsa **{gui-vencord-pick}** düğmesine basıp dosyayı göster.",
            "Sonuca bak. PhoeCord hangi eklentileri açtığını ve hangilerinin kendisinde olmadığını yazar.",
            `Discord'u tamamen kapat (sistem tepsisinden de) ve ${SHORTCUT} kısayoluyla aç. Bazı eklentiler ancak bundan sonra çalışmaya başlar.`,
          ] },
          { p: "Yalnızca Vencord'da açık olan eklentiler açılır. Bir ayar, PhoeCord'daki eklentide aynı ad ve türde bir ayar varsa kopyalanır. Vencord'un olduğu gibi kalır." },
          { p: "Terminalde aynı iş: `phoecord import-vencord`. `settings.json` dosyasının yerini kendin vermek istersen `--path` ekle." },
        ],
      },
      {
        title: "Temanı taşı",
        howto: true,
        blocks: [
          { ol: [
            `Discord'u ${SHORTCUT} kısayoluyla aç ve Discord ayarlarına gir.`,
            "Soldaki listenin sonunda PhoeCord bölümünü bul ve **{phoenix-sidebar-themes}** sayfasını aç.",
            "**{phoenix-themes-import}** düğmesine bas ve temanın `.css` dosyasını seç.",
            "Listede temaya tıkla. Discord'un kendi görünüm ayarı koyu ya da açık temada olsun: renkli Nitro temaları PhoeCord temasının üstünü boyar.",
          ] },
          { p: "Yalnızca renkler gelir. Yerleşim, yazı tipleri ve diğer CSS kuralları gelmez, çünkü Phoenix bir web sayfası değil. Midnight, system24, ClearVision ve dört Catppuccin çeşidi zaten listede var, onları içe aktarman gerekmez." },
        ],
      },
      {
        title: "Bilinen Vencord eklentileri ve buradaki durumları",
        blocks: [
          { p: "Bu kısa bir liste. Tüm eklentiler, ayarlarıyla birlikte [eklentiler sayfasında](/tr/plugins)." },
          { plugins: [
            { name: "MessageLogger", note: "Ayrı bir düzenleme geçmişi penceresi yok" },
            { name: "FakeNitro", note: "Başkaları bağlantı ya da görsel görür. Yayın kalitesi: Windows" },
            { name: "PinDMs", note: "Kategorilerle" },
            { name: "SpotifyControls" },
            { name: "PlatformIndicators" },
            { name: "Translate", note: "Metin Google Çeviri'ye gider" },
            { name: "SilentTyping" },
            { name: "NoTrack", note: "Baştan açık gelen tek eklenti" },
            { name: "ClearURLs" },
            { name: "PermissionsViewer" },
            { name: "ViewIcons" },
            { name: "ImageZoom", note: "Linux'ta ayrı bir pencerede" },
            { name: "CallTimer", note: "Başkalarının süresi: yalnızca Windows" },
            { name: "VolumeBooster", note: "%200'ün üstü: yalnızca Windows" },
            { name: "ShowHiddenThings", note: "Zaman aşımları ve duraklatılan davetler; moderatör paneli yok" },
            { name: "TypingIndicator" },
            { name: "WhoReacted", note: "Süper tepkiler yok" },
            { name: "RoleColorEverywhere", note: "Anketlerde ve tepki listelerinde yok" },
            { name: "CharacterCounter", note: "Yalnızca Windows" },
            { name: "VoiceMessages", note: "`/phoecord voicemessage`; 1.6.0'dan beri sohbet çubuğunda düğme (Windows)" },
            { name: "RelationshipNotifier" },
            { name: "ReadAllNotificationsButton" },
          ] },
        ],
      },
      {
        title: "Neler yok?",
        blocks: [
          { ul: [
            "BetterFolders, BlurNSFW, CustomIdle, IgnoreActivities, OpenInApp ve VcNarrator PhoeCord'da yok. CustomRPC açılamıyor.",
            "Vencord'un CSS parçaları çalışmaz, çünkü biçimlendirilecek bir web sayfası yok. PhoeCord'un 1.6.0'dan beri [Phoenix kurallarıyla](/tr/wiki/themes#quick-css) kendi hızlı CSS'i var.",
            "Tarayıcının geliştirici araçları için yazılan eklentilerin ve web sürümü düzeltmelerinin Phoenix'te bir işi yok.",
            "Mac'te, ekranda bir şey gösteren eklentilerin daha azı çalışır. Bkz. [Mac'te Discord Phoenix](/tr/guides/discord-phoenix-mac).",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Eski Discord'umda Vencord kalabilir mi?", a: "Evet. PhoeCord, Vencord'un dosyalarına dokunmaz. Phoenix de normal Discord'un yanında durur." },
      { q: "PhoeCord normal Discord'da da çalışır mı?", a: "Kısmen. Orada ClearURLs ve SilentTyping gibi, Discord trafiği üzerinde çalışan eklentiler iş görür. Temalar, ayar sayfaları ve düğmeler için Phoenix gerekir." },
      { q: "Vencord için yazılmış üçüncü taraf eklentiler (userplugin) çalışır mı?", a: "Hayır, TypeScript kodları Phoenix'te çalışamaz. Başkalarının yazdığı eklentiler için PhoeCord'un kendi biçimi var: [eklenti yazma](/tr/wiki/plugin-dev)." },
    ],
  },
  {
    slug: "get-discord-phoenix",
    title: "Discord Phoenix nasıl kurulur?",
    description: "Discord Phoenix'i edinmenin iki yolu: erken erişimin varsa Discord ayarlarındaki geçiş düğmesi, Phoenix sayfası yoksa PhoeCord ile kurulum.",
    lead: "Phoenix, Discord'un bilgisayarlar için yeni yerel istemcisi. Discord sana sunuyorsa tek bir düğme yeter. Sunmuyorsa Windows ve Linux'ta PhoeCord kurabilir.",
    sections: [
      {
        title: "Erken erişimin varsa",
        howto: true,
        blocks: [
          { ol: [
            "Discord'u aç ve **Kullanıcı Ayarları → Phoenix** sayfasına gir.",
            "**Switch to Phoenix** düğmesine bas. Discord, Phoenix olarak yeniden başlar.",
          ] },
          { p: "Aynı sayfadan geri dönebilirsin. Bu seçim yalnızca o bilgisayar için geçerli. Bu Phoenix'i Discord kendisi günceller." },
          { p: `Eklenti ve tema da istiyorsan [PhoeCord'u kur](/tr/download) ve bundan sonra Discord'u ${SHORTCUT} kısayoluyla aç. Discord'un kendi kısayolu Phoenix'i PhoeCord olmadan başlatır.` },
        ],
      },
      {
        title: "Ayarlarında Phoenix sayfası yoksa",
        howto: true,
        blocks: [
          { p: "Bu yol Windows 10 ve 11 (x64) ile Linux (x86_64) için." },
          { ol: [
            "[PhoeCord'u indir](/tr/download), kur ve penceresini aç.",
            "**{gui-tab-install}** sekmesinde **{gui-phoenix-install-title}** kartını bul.",
            "Seçimi **{gui-dbuild-channel-stable}** olarak bırak ve **{gui-phoenix-install-action|Stable}** düğmesine bas. PhoeCord, Discord'un kendi paketini Discord'dan indirir ve SHA-256 değerini kontrol eder.",
            "Daha önce basmadıysan **{gui-install-action}** düğmesine bas. Sistemin, PhoeCord'un yerel sertifikasını onaylamanı isteyebilir.",
            `Discord'u ${SHORTCUT} kısayoluyla aç ve giriş yap.`,
          ] },
          { p: "Terminalde: `phoecord phoenix install`. Canary için `--release canary` ekle." },
        ],
      },
      {
        title: "Mac'te",
        blocks: [
          { p: "PhoeCord, Mac'e Phoenix kuramaz. Discord'un sana erken erişim vermesi gerekir. Ondan sonra PhoeCord, Apple Silicon işlemcili Mac'lerde Phoenix ile çalışır: [Mac'te Discord Phoenix](/tr/guides/discord-phoenix-mac)." },
        ],
      },
      {
        title: "Stable mı, Canary mi?",
        blocks: [
          { p: `Stable'ı seç. PhoeCord'un bu sürümü Stable ${STABLE} ile kontrol edildi. Canary'ye değişiklikler daha erken gelir ve daha sık bozulur. Desteklenen tüm sürümler [gereksinimler](/tr/wiki/start#requirements) bölümünde.` },
          { p: "Windows'ta PhoeCord yeni bir Discord sürümünü henüz tanımıyorsa Discord yine açılır, ama PhoeCord güncellenene kadar eklentisiz çalışır." },
        ],
      },
    ],
    questions: [
      { q: "Phoenix eski Discord'umun yerine mi geçer?", a: "Hayır. Onun yanında durur, eskisini kullanmaya devam edebilirsin." },
      { q: "Discord \"This app isn't available for your account\" diyor.", a: `Phoenix, PhoeCord olmadan başlatılmış. Kapat ve ${SHORTCUT} kısayoluyla ya da PhoeCord penceresinden aç.` },
      { q: "Discord \"Build expired\" diyor.", a: "Discord bir sürümü, çıkışından 14 gün sonra durdurur. Güncelle: **{gui-tab-install}** sekmesi, **{gui-dbuild-title}** kartı. Daha yenisi yoksa Discord ayarlarındaki PhoeCord sayfasında **{phoenix-pc-no-expiry}** seçeneğini aç. Discord çok eski bir sürümü yine de kabul etmeyebilir." },
      { q: "Hiçbir şey kurmadan deneyebilir miyim?", a: "Windows'ta evet. [PhoeCord Portable](/tr/download#portable), Phoenix ve PhoeCord'u tek klasörde sunar. Klasörün dışında yalnızca PhoeCord'un yerel sertifikası kalır." },
    ],
  },
  {
    slug: "betterdiscord-on-discord-phoenix",
    title: "Discord Phoenix'te BetterDiscord eklentileri ve temaları",
    description: "BetterDiscord eklentileri Discord Phoenix'te çalışmaz. Popüler olanların PhoeCord'daki karşılıkları, karşılığı olmayanlar ve tema içe aktarma.",
    lead: "BetterDiscord'un eklenti dosyaları Phoenix'te çalışmıyor. Yine de popüler olanların çoğunun işini yapan bir PhoeCord eklentisi var, temaların da renkleri alınabiliyor.",
    sections: [
      {
        title: ".plugin.js ve .theme.css dosyalarına ne olur?",
        blocks: [
          { ul: [
            "`.plugin.js` dosyası, normal Discord uygulaması için yazılmış JavaScript'tir. Phoenix'in içinde JavaScript yok, bu yüzden dosya orada PhoeCord ile de onsuz da çalışmaz.",
            "`.theme.css` dosyası içe aktarılabilir. Renkleri gelir, CSS'in geri kalanı gelmez.",
            "BetterDiscord'un eklenti listesi ve ayarları içe aktarılamaz. Eklentileri elle açman gerekir.",
          ] },
        ],
      },
      {
        title: "Aynı işi hangi PhoeCord eklentisi yapıyor?",
        blocks: [
          { p: "Soldaki sütun, betterdiscord.app sitesindeki eklenti listesinden 25 Aralık 2026'da alındı. Bunlar farklı kişilerin yazdığı farklı eklentiler, bu yüzden ayrıntılarda ayrılırlar." },
          { matches: [
            { theirs: "CallTimeCounter", ours: ["CallTimer"] },
            { theirs: "Translator", ours: ["Translate"], note: "Google Çeviri kullanır" },
            { theirs: "SpotifyControls", ours: ["SpotifyControls"] },
            { theirs: "GameActivityToggle", ours: ["GameActivityToggle"] },
            { theirs: "ReadAllNotificationsButton", ours: ["ReadAllNotificationsButton"] },
            { theirs: "BetterVolume", ours: ["VolumeBooster"], note: "Kaydırıcıyla %200'ün üstü, yalnızca Windows" },
            { theirs: "InvisibleTyping", ours: ["SilentTyping"] },
            { theirs: "ImageUtilities", ours: ["ImageZoom", "ReverseImageSearch"], note: "İki eklenti; yalnızca yakınlaştırma ve arama" },
            { theirs: "PermissionsViewer", ours: ["PermissionsViewer"] },
            { theirs: "NotificationSounds", ours: ["CustomSounds"], note: "Yalnızca Windows" },
            { theirs: "DoNotTrack", ours: ["NoTrack"], note: "Baştan açık gelir" },
            { theirs: "ShowConnections", ours: ["ShowConnections"] },
            { theirs: "EditUsers", ours: ["EditUsers"], note: "Renk ve görseller: yalnızca Windows" },
            { theirs: "QuickMention", ours: ["QuickMention"], note: "Çubukta değil, mesajın menüsünde" },
            { theirs: "PlatformIndicators", ours: ["PlatformIndicators"] },
            { theirs: "CharCounter", ours: ["CharacterCounter"], note: "Yalnızca Windows" },
            { theirs: "PinDMs", ours: ["PinDMs"] },
            { theirs: "CustomStatusPresets", ours: ["StatusPresets"] },
            { theirs: "ViewProfilePicture", ours: ["ViewIcons"] },
            { theirs: "RevealAllSpoilers", ours: ["RevealAllSpoilers"], note: "Ctrl ile tıklayarak değil, menüden" },
            { theirs: "FreeEmojis", ours: ["FakeNitro"] },
            { theirs: "SplitLargeMessages", ours: ["SplitLargeMessages"], note: "1.6.0'dan beri" },
            { theirs: "BetterFriendList", ours: ["BetterFriendList"], note: "1.6.0'dan beri" },
            { theirs: "BetterFormattingRedux", ours: ["FormattingBar"], note: "Daha az düğme, 1.6.0'dan beri" },
            { theirs: "CollapsibleUI", ours: ["CollapsibleUI"], note: "Windows ve Linux, 1.6.0'dan beri" },
            { theirs: "RemovedConnectionAlerts", ours: ["RelationshipNotifier"] },
          ] },
          { p: "PhoeCord'da karşılığı olmayanlar: FriendNotifications, ChannelTabs, BetterFolders ve PasscodeLock." },
        ],
      },
      {
        title: "Eklentileri aç",
        howto: true,
        blocks: [
          { ol: [
            "[PhoeCord'u indir](/tr/download), kur ve **{gui-tab-install}** sekmesinde **{gui-install-action}** düğmesine bas.",
            "**{gui-tab-plugins}** sekmesini aç, arama kutusuna adını yaz ve eklentiyi aç.",
            `Discord'u ${SHORTCUT} kısayoluyla aç. Aynı liste Discord ayarlarında da var: PhoeCord bölümü, **{phoenix-sidebar-plugins}** sayfası.`,
          ] },
        ],
      },
      {
        title: "BetterDiscord temasını içe aktar",
        howto: true,
        blocks: [
          { ol: [
            "Phoenix'te Discord ayarlarını aç, PhoeCord bölümünde **{phoenix-sidebar-themes}** sayfasına gir.",
            "**{phoenix-themes-import}** düğmesine bas ve `.theme.css` dosyasını seç. Düğmede Vencord yazar, ama iki mod da aynı tür dosyayı kullanır.",
            "Uygulamak için listede yeni temaya tıkla.",
          ] },
          { p: "Çoğunlukla renklerden oluşan bir tema aslına yakın görünür. Pencerenin düzenini değiştiren bir tema ise başka renkte bir Discord'a dönüşür." },
        ],
      },
    ],
    questions: [
      { q: "BetterDiscord ve PhoeCord aynı bilgisayarda olabilir mi?", a: "Evet. BetterDiscord normal Discord'unda kalır, PhoeCord ise Phoenix'te çalışır. Bunlar iki ayrı program." },
      { q: "Eklentim tabloda yok.", a: "[Eklentiler sayfasında](/tr/plugins) ne yaptığına göre ara. Bir şey çıkmazsa [Discord sunucumuzda](" + DC + ") iste." },
    ],
  },
  {
    slug: "discord-phoenix-linux",
    title: "Linux'ta Discord Phoenix",
    description: "Debian, Ubuntu, Mint, Fedora, openSUSE ve Arch'ta PhoeCord ile Discord Phoenix kurulumu: paketler, gereken kütüphaneler, komutlar ve çalışmayanlar.",
    lead: "Phoenix'in Linux sürümü var. Bu sayfa onu PhoeCord ile kurar, gereken kütüphaneleri sayar ve henüz nelerin çalışmadığını söyler.",
    sections: [
      {
        title: "Neler gerekiyor?",
        blocks: [
          { ul: [
            "64 bit Intel veya AMD işlemcili bir bilgisayar (x86_64).",
            "`libxkbcommon-x11`. Bu olmadan Phoenix açılmaz. Debian, Ubuntu ve Mint: `sudo apt install libxkbcommon-x11-0`. Arch: `sudo pacman -S libxkbcommon-x11`.",
            "`certutil`. PhoeCord'un yerel sertifikasına güvenilmesi için gerekir. Debian, Ubuntu ve Mint: `libnss3-tools`. Fedora: `nss-tools`. Arch: `nss`.",
          ] },
        ],
      },
      {
        title: "Kurulum",
        howto: true,
        blocks: [
          { ol: [
            "[PhoeCord'u indir](/tr/download): Debian, Ubuntu ve Mint için `.deb`, Fedora ve openSUSE için `.rpm`.",
            "Dosyayı `sudo apt install ./<dosya>` ya da `sudo dnf install ./<dosya>` ile kur.",
            "Uygulama menüsünden **PhoeCord**'u aç.",
            "Phoenix henüz yok mu? **{gui-tab-install}** sekmesinde **{gui-phoenix-install-action|Stable}** düğmesine bas. PhoeCord, Discord'un kendi Linux paketini indirir.",
            "**{gui-install-action}** düğmesine bas.",
            `Açık bir Discord varsa kapat ve uygulama menüsündeki ${SHORTCUT} girdisiyle başlat.`,
          ] },
          { p: "Arch ve diğer dağıtımlar için [sürümler](https://github.com/Nanda070/phoecord/releases) sayfasından `phoecord-*-linux-x86_64.tar.gz` arşivini al. Bu, penceresi olmayan komut satırı aracıdır:" },
          { code: "phoecord phoenix install             # henüz Phoenix yoksa\nphoecord setup                       # sertifika ve proxy\nphoecord launch --channel phoenix" },
        ],
      },
      {
        title: "Ne çalışıyor, ne çalışmıyor?",
        blocks: [
          { p: `PhoeCord'un Linux'ta desteklediği Phoenix Stable sürümleri: ${list([STABLE, ...STABLE_OLDER], "tr")}. Temalar, ayar sayfaları, menü girdileri ve eklentilerin çoğu çalışıyor.` },
          { p: "Linux'ta olmayanlar:" },
          { ul: [
            "[CharacterCounter](/tr/plugins/CharacterCounter), %200'ün üstünde ses ([VolumeBooster](/tr/plugins/VolumeBooster)), [CustomSounds](/tr/plugins/CustomSounds) ve [WebScreenShare](/tr/plugins/WebScreenShare).",
            "Üye listesindeki sunucu sahibi tacı ve yayıncı modunun kendiliğinden açılması.",
            "Eklentinin kendi sayfasında yalnızca Windows (\"Windows only\") denen her şey.",
          ] },
          { p: "[NoMiddleClickPaste](/tr/plugins/NoMiddleClickPaste) ise yalnızca Linux için: farenin orta tuşunun yapıştırmasını engeller." },
        ],
      },
      {
        title: "Bir sorun varsa",
        blocks: [
          { ul: [
            "Discord açılmıyor: önce `libxkbcommon-x11` kurulu mu, ona bak.",
            "Discord bir türlü bağlanmıyor: sertifikaya güvenilmiyor. `certutil` aracını kur, `phoecord trust` komutunu çalıştır ve Discord'u yeniden başlat.",
            "PhoeCord'dan hiçbir iz yok: büyük ihtimalle Discord kendi menü girdisinden açılmış. Öyle değilse `~/.local/share/phoecord/` klasöründeki `loader.log` dosyasına bak.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Flatpak ile kurulan Discord'da çalışır mı?", a: "PhoeCord, Flatpak klasöründeki Phoenix'i görür, ama onu korumalı alanın dışından başlatmak denenmedi. PhoeCord'un kurduğu Phoenix'i kullan." },
      { q: "PhoeCord Linux'ta nasıl güncellenir?", a: "`.deb` ve `.rpm` sürümleri güncellemeleri kendisi arar. Kurmak için PhoeCord penceresi parolanı sorar. Arşiv kendiliğinden güncellenmez." },
      { q: "Nasıl kaldırırım?", a: "PhoeCord penceresinde **{gui-uninstall}** düğmesine bas, sonra `sudo apt remove phoecord` ya da `sudo dnf remove phoecord` komutunu çalıştır." },
    ],
  },
  {
    slug: "discord-phoenix-mac",
    title: "Mac'te Discord Phoenix",
    description: "Apple Silicon işlemcili Mac'te eklentili ve temalı Discord Phoenix: neler gerekiyor, macOS uyarıları nasıl geçilir ve hangi eklentiler çalışmaz?",
    lead: "PhoeCord, Apple Silicon işlemcili Mac'lerde Phoenix ile çalışıyor. macOS bu sırada birkaç izin istiyor. Bu sayfa hepsini sırayla anlatıyor.",
    sections: [
      {
        title: "Neler gerekiyor?",
        blocks: [
          { ul: [
            "M1 veya daha yeni işlemcili bir Mac. Intel işlemcili Mac'ler için hazır indirme yok, yalnızca [kaynak koddan derleme](/tr/wiki/development#build) var.",
            "macOS 13 Ventura veya daha yenisi.",
            "Discord'un kendisinden gelen Phoenix: **Kullanıcı Ayarları → Phoenix → Switch to Phoenix**. PhoeCord, Mac'e Phoenix kuramaz. Ayarlarında bu sayfa yoksa erken erişimi beklemen gerekir.",
          ] },
        ],
      },
      {
        title: "PhoeCord'u kur",
        howto: true,
        blocks: [
          { ol: [
            "Apple Silicon için `.dmg` dosyasını [indir](/tr/download) ve **PhoeCord**'u **Uygulamalar** klasörüne sürükle.",
            "PhoeCord'u aç. macOS uygulamayı doğrulayamadığını söyler. **Bitti** düğmesine bas, uygulamayı Çöp Sepeti'ne taşıma.",
            "**Sistem Ayarları → Gizlilik ve Güvenlik** bölümünü aç, PhoeCord ile ilgili satıra kadar in ve **Yine de Aç** düğmesine bas. Bunu bir kez yaparsın.",
            "**{gui-tab-install}** sekmesinde **{gui-install-action}** düğmesine bas. macOS, PhoeCord'un yerel sertifikasına güvenmek için parolanı sorar.",
            "Listede Discord Phoenix yoksa macOS, Discord'un klasörünü gizliyordur. **{gui-open-privacy}** düğmesine bas, **Tam Disk Erişimi** bölümünde PhoeCord'u etkinleştir, sonra **{gui-check-again}** düğmesine bas.",
            "Discord'dan tamamen çık. Sonra onu PhoeCord penceresinden ya da PhoeCord'un senin kullanıcı klasöründeki Uygulamalar'a koyduğu `Discord … (PhoeCord)` uygulamasıyla aç. Spotlight ile bulabilirsin.",
          ] },
          { p: "Dock'tan veya Finder'dan açılan Discord, PhoeCord olmadan başlar." },
        ],
      },
      {
        title: "Neler çalışıyor?",
        blocks: [
          { p: `PhoeCord'un Mac'te desteklediği Phoenix Stable sürümleri: ${list(MACOS, "tr")}. Discord trafiğini değiştiren eklentiler, PhoeCord'un ayar sayfaları, temalar, sağ tık menülerindeki girdiler ve ekranda bir şey gösteren eklentilerin bir kısmı çalışıyor.` },
          { p: "Geri kalan eklentiler kapalı kalır, çünkü henüz Apple Silicon'a taşınmadılar. PhoeCord'un eklentiler sayfası bunları işaretler. Açılan, Phoenix'in PhoeCord tarafından yeniden imzalanmış bir kopyasıdır; Discord'un kendi uygulaması değişmez. Bu yüzden bir kez daha giriş yapman gerekebilir." },
        ],
      },
      {
        title: "Bir sorun varsa",
        blocks: [
          { ul: [
            "macOS, PhoeCord'un hasarlı olduğunu söylüyor: Terminal'de `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` komutunu çalıştır ve uygulamayı yeniden aç.",
            "macOS sertifikaya güvenmediği için Discord başlamıyor: Terminal'de `phoecord trust` komutunu çalıştır ve Mac parolanı gir.",
            "1.5.10 veya daha yeni bir sürüme güncelledikten sonra Phoenix listeden kayboldu: PhoeCord'u Tam Disk Erişimi listesinden çıkar ve yeniden ekle.",
            "\"Build expired\": Discord ayarlarındaki PhoeCord sayfasında **{phoenix-pc-no-expiry}** seçeneğini aç.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "PhoeCord, Mac'te erken erişim olmadan Phoenix'i açabilir mi?", a: "Hayır. Phoenix'i orada indiremez, güncel Mac sürümlerinde Discord'un kendi erişim ekranını da geçemez." },
      { q: "PhoeCord'u nasıl kaldırırım?", a: "Önce PhoeCord penceresinde **{gui-uninstall}** düğmesine bas, sonra uygulamayı Çöp Sepeti'ne taşı." },
    ],
  },
  {
    slug: "discord-blocked",
    title: "Discord açılmıyor, erişim engelli",
    description: "Ağında Discord engelli mi? PhoeCord'un deneysel Engel aşma sekmesi nasıl açılır, durumlar ne anlama gelir ve işe yaramazsa ne yapmalısın?",
    lead: "PhoeCord'da Discord'a giden yolu kendisi arayan deneysel bir sekme var. Senin ağında çalışmayabilir. Nasıl deneyeceğin burada.",
    sections: [
      {
        title: "Engel aşma ne yapıyor?",
        blocks: [
          { p: "PhoeCord; girişi, sohbeti, görselleri ve dosyaları ayrı ayrı kontrol eder. Yanıt veriyorlarsa hiçbir şeyi değiştirmez. Vermiyorlarsa yöntemleri sırayla dener ve bu ağda neyin işe yaradığını aklında tutar." },
          { p: "Yalnızca Discord trafiğinin değişmesi hedeflenir. Diğer siteler ve oyunlar olduğu gibi kalır, trafiğin başkasının sunucusundan geçmez. Ağ, Discord için yanlış adres veriyorsa PhoeCord doğrusunu herkese açık bir DNS hizmetine (Cloudflare, Google veya AdGuard) sorar." },
          { note: "Bu deneysel bir özellik. Senin ağında çalışmayabilir ve ağda bir şey değişirse çalışmayı bırakabilir. Sen açana kadar kapalıdır." },
        ],
      },
      {
        title: "Nasıl açılır?",
        howto: true,
        blocks: [
          { ol: [
            "[PhoeCord'u indir](/tr/download), kur ve **{gui-tab-install}** sekmesinde **{gui-install-action}** düğmesine bas.",
            "**{gui-tab-bypass}** sekmesine geç ve **{gui-bypass-switch}** seçeneğini aç. **{gui-bypass-far}** ayarını şimdilik **{gui-bypass-far-light}** olarak bırak.",
            "Discord'u tamamen kapat (sistem tepsisinden de) ve PhoeCord penceresinden aç.",
            "**{gui-tab-bypass}** sekmesini izle. İlk arama birkaç dakika sürebilir. **{gui-bypass-working}** yazıyorsa giriş ve sohbet çalışıyor demektir.",
            "Bir kez ses kanalına gir. Seni duymuyorlarsa bir dakika bekle, çık ve yeniden gir: PhoeCord ses için başka bir yöntem dener.",
          ] },
          { p: "Sürücüsüz yöntemler sese yalnızca Windows'taki Discord Phoenix'te yardım edebilir." },
        ],
      },
      {
        title: "Windows: bu yetmezse",
        blocks: [
          { p: "Aynı sekmede **{gui-bypass-flow-download}**, ardından **{gui-bypass-ask-go}** düğmesine bas. Windows bir kez yönetici izni ister. Flow iki şey ekler: PhoeCord'un yalnızca gerektiğinde başlattığı bir hizmet ve ağ paketlerini değiştirebilen WinDivert sürücüsü." },
          { ul: [
            "Antivirüs programın WinDivert'e itiraz edebilir. Bir dosyayı engellerse PhoeCord, Flow olmadan devam eder.",
            "Bir oyunun hile koruması sürücüyü kabul etmeyebilir. **{gui-bypass-games-switch}** seçeneği o sırada Flow'u durdurur. Sen açana kadar kapalıdır.",
            "Flow kartındaki **{gui-bypass-flow-remove}** düğmesi hizmeti, sürücüyü ve klasörü bilgisayarından siler.",
          ] },
        ],
      },
      {
        title: "Durum satırı ne diyor?",
        blocks: [
          { table: { head: ["Durum", "Ne yapmalı"], rows: [
            ["{gui-bypass-not-running}", "Discord'u PhoeCord penceresinden aç"],
            ["{gui-bypass-checking}", "Bekle, PhoeCord yöntemleri deniyor"],
            ["{gui-bypass-working}", "Bir şey yapma. Alttaki satırlar her parçayı ayrı gösterir"],
            ["{gui-bypass-failed}", "**{gui-bypass-pick-button}** düğmesine bas, Windows'ta Flow'u indir ya da başka bir ağ dene"],
            ["{gui-bypass-offline}", "Bu engele benzemiyor. İnternetini kontrol et"],
            ["{gui-bypass-other-tool}", "zapret, GoodbyeDPI ya da benzeri bir araç açık. İkisinden birini kullan"],
            ["{gui-bypass-upstream}", "Discord, **{gui-tab-settings}** sekmesindeki proxy üzerinden gidiyor. PhoeCord'un aramasını istiyorsan oradan sil"],
          ] } },
        ],
      },
      {
        title: "Hiçbiri işe yaramazsa",
        blocks: [
          { ul: [
            "Diğer engel aşma araçlarını ve VPN'leri kapatıp **{gui-bypass-pick-button}** düğmesine bas. Ya da sende çalışanı kullan ve PhoeCord'daki seçeneği kapat.",
            "Başka bir ağ dene, örneğin telefonunun mobil erişim noktasını.",
            "Kendi proxy'n varsa **{gui-tab-settings}** sekmesinde **{gui-settings-upstream}** bölümüne yaz.",
            "Discord penceresi açılmadan takılıyor mu? Takılan, Discord'un güncelleme programı. Sürücüsüz yöntemler onu kapsamaz.",
            "Bize [Discord](" + DC + ") veya [GitHub](https://github.com/Nanda070/phoecord/issues) üzerinden yaz ve PhoeCord'un veri klasöründeki `bypass-status.json` dosyasını ekle (Windows: `%APPDATA%\\phoecord`). İçinde adres ve ağ adı bulunmaz.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Bu bir VPN mi?", a: "Hayır. Arada bir sunucu yok ve adresin aynı kalır. Yalnızca bilgisayarının Discord ile konuşma biçimi değişir." },
      { q: "Engelli başka siteleri de açar mı?", a: "Hayır, yalnızca Discord için." },
      { q: "Zaten VPN veya zapret kullanıyorum. Buna gerek var mı?", a: "Discord sende çalışıyorsa yok. PhoeCord kendi bağlantılarını senin proxy'n üzerinden de gönderebilir: **{gui-tab-settings}**, **{gui-settings-upstream}**." },
    ],
  },
];
