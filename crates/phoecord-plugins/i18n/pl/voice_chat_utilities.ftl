# VoiceChatUtilities: log lines.
voice_chat_utilities-done = { $action } na kanale { $channel } zakończone: członkowie: { $count }, niepowodzenia: { $failed }
voice_chat_utilities-failed = VoiceChatUtilities nie zadziałało dla użytkownika { $user }: { $error }

# Settings tab labels (2.4.2)
setting-wait-after = Akcje przed przerwą
setting-wait-seconds = Przerwa, sekundy

# The channel menu entry and its windows
menu-voice-tools = Narzędzia głosowe
voice_chat_utilities-window-count = Członkowie oprócz ciebie: { $count }
voice_chat_utilities-button-disconnect = Rozłącz wszystkich
voice_chat_utilities-button-mute = Wycisz wszystkich
voice_chat_utilities-button-unmute = Odcisz wszystkich
voice_chat_utilities-button-deafen = Wyłącz dźwięk wszystkim
voice_chat_utilities-button-undeafen = Włącz dźwięk wszystkim
voice_chat_utilities-button-move = Przenieś wszystkich na…
voice_chat_utilities-no-target = Ten serwer nie ma innego kanału głosowego.
voice_chat_utilities-not-voice-menu = To nie jest kanał głosowy.
voice_chat_utilities-window-close = Zamknij
# The `/phoecord` answers.
voice_chat_utilities-started = Rozpoczęto { $action } dla członków <#{ $channel }>: { $count }.
voice_chat_utilities-stopped = Zatrzymano trwające zadania: { $count }.
voice_chat_utilities-idle = Żadna akcja na kanale głosowym nie trwa.
voice_chat_utilities-status-line = { $action } na <#{ $channel }>: wykonano { $done } z { $count }.
voice_chat_utilities-bad-action = Nieznana akcja `{ $action }`. Użyj disconnect, mute, unmute, deafen, undeafen, move, stop lub status.
voice_chat_utilities-need-channel = Podaj kanał głosowy jako identyfikator lub wzmiankę.
voice_chat_utilities-unknown-channel = Kanał `{ $channel }` jest nieznany.
voice_chat_utilities-not-voice = <#{ $channel }> nie jest kanałem głosowym ani sceną.
voice_chat_utilities-need-target = Przeniesienie wymaga docelowego kanału głosowego.
voice_chat_utilities-bad-target = `{ $channel }` nie jest innym kanałem głosowym tego samego serwera.
voice_chat_utilities-empty = Na <#{ $channel }> nikogo nie ma.
voice_chat_utilities-nobody = Na <#{ $channel }> nie ma nikogo poza tobą.
