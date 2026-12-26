# The /phoecord command. Text built inside a `/phoecord <name>` subcommand's body runs as this
# plugin, so such texts of other plugins live here, with the plugin id as key prefix.
plugins-header = Wtyczki PhoeCord
plugin-off = Wtyczka `{ $id }` jest wyłączona. Włącz ją poleceniem `/phoecord toggle { $id }`.
unknown-command = Nieznane polecenie `{ $name }`.
toggle-unknown = Nie ma wtyczki o nazwie `{ $id }`. Spróbuj `/phoecord plugins`.
toggle-self = `{ $id }` nie może się tu wyłączyć; użyj `phoecord disable { $id }`.
toggle-on = `{ $id }` jest teraz włączona.
toggle-off = `{ $id }` jest teraz wyłączona.
toggle-reconnect = Zadziała, gdy Discord połączy się ponownie (Ctrl+R).
toggle-failed = Nie udało się przełączyć `{ $id }`: { $error }
owned-no-reply = Polecenie `/phoecord { $name }` się nie wykonało. Czy wtyczka jest włączona? Włącz ją poleceniem `/phoecord toggle { $id }`.
# fake_deafen
fake_deafen-on = Udawane wyłączenie dźwięku jest **włączone**: inni widzą cię z wyciszonym mikrofonem i wyłączonym dźwiękiem.
fake_deafen-off = Udawane wyłączenie dźwięku jest **wyłączone**.
fake_deafen-unknown-state = Nieznany stan `{ $state }`. Użyj `on` lub `off`.

# AntiRickroll: `/phoecord rickrolls`.
anti_rickroll-none = Nie znaleziono jeszcze żadnych linków z rickrollem.
anti_rickroll-header = Wiadomości z linkami z rickrollem: { $count }
anti_rickroll-line-known = { $channel }, wiadomość { $message }: `{ $url }` to znany rickroll.
anti_rickroll-line-custom = { $channel }, wiadomość { $message }: `{ $url }` pasuje do jednego z twoich filtrów rickrolli.

# rmcord: the command ran without the plugin handling the interaction (shown by the command plugin).
rmcord-no-reply = Polecenie rmcord się nie wykonało. Czy wtyczka jest włączona? Włącz ją poleceniem `/phoecord toggle rmcord`.

# SilentDelete: the command ran without the plugin handling the interaction (shown by the command plugin).
silent_delete-no-reply = Polecenie SilentDelete się nie wykonało. Czy wtyczka jest włączona? Włącz ją poleceniem `/phoecord toggle silent_delete`.
voice_chat_utilities-no-reply = Nie ma nic do pokazania: uruchom to jako `/phoecord vcu`.
# QuestMaster: `/phoecord quests`.
quest_master-opening = Otwieranie okna QuestMaster.
quest_master-starting = QuestMaster się uruchamia; postęp trafia do dziennika PhoeCord.
quest_master-already = QuestMaster już działa. `/phoecord quests status` pokazuje stan; `/phoecord quests retry` uruchamia go ponownie.
quest_master-stopping = QuestMaster się zatrzymuje.
quest_master-not-running = QuestMaster nie działa.
quest_master-retry = QuestMaster za chwilę uruchomi się ponownie; potem wybierz misje poleceniem `/phoecord quests start`.
quest_master-claiming = Odbieranie nagrody za `{ $id }`; wynik trafi do dziennika.
quest_master-claim-none = `{ $id }` nie ma nagrody do odebrania.
quest_master-claim-missing = Podaj misję: `/phoecord quests claim <id misji>`.
quest_master-unknown-action = Nieznana akcja `{ $action }`. Użyj open, list, start, stop, status, claim lub retry.
quest_master-list-empty = Nie wczytano jeszcze misji; trwa ich wczytywanie. Uruchom polecenie ponownie za chwilę.
quest_master-list-header = Misje: { $count }
quest_master-list-line = `{ $id }` { $name }: { $type }, { $label }: { $reward }
quest_master-status-header = QuestMaster: { $phase }, pętla #{ $loop }
quest_master-status-empty = Nie ma jeszcze zadań.
quest_master-status-line = `{ $id }` { $name }: { $type }, { $state }, { $cur }/{ $max }
quest_master-phase-idle = nie działa
quest_master-phase-loading = wczytywanie misji
quest_master-phase-picker = oczekiwanie na `/phoecord quests start`
quest_master-phase-running = działa
quest_master-phase-finished = cykl zakończony
quest_master-st-queue = w kolejce
quest_master-st-pending = oczekuje
quest_master-st-running = w toku
quest_master-st-completed = ukończona
quest_master-st-claimed = odebrana
quest_master-st-failed = przerwana
quest_master-st-enroll = wymagane działanie: zaakceptuj misję w Discordzie
quest_master-st-claimable = ukończona, odbierz poleceniem `/phoecord quests claim { $id }`
quest_master-st-claim-waiting = odbieranie...
quest_master-st-claim-failed = wymagane działanie: sprawdź, czy Discord nie pokazuje captchy
quest_master-consent-none = Żadna autoryzacja nie czeka na odpowiedź.
quest_master-consent-other = Oczekująca autoryzacja dotyczy aplikacji `{ $id }`.
quest_master-consent-yes = Autoryzowanie aplikacji `{ $id }` dla misji osiągnięcia.
quest_master-consent-no = Bez autoryzacji aplikacji `{ $id }`.
