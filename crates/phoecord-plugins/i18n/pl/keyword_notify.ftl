# KeywordNotify: the notification and `/phoecord keywords`.
keyword_notify-plugin-title = KeywordNotify
keyword_notify-invalid = Słowa kluczowe, które nie są prawidłowymi wyrażeniami regularnymi i zostały pominięte: { $count }.
keyword_notify-title = „{ $text }” w { $place }
keyword_notify-header = **Ostatnie dopasowania słów kluczowych**
keyword_notify-line = „{ $text }” w { $place }, { $author }: { $link }
keyword_notify-none = Brak dopasowań słów kluczowych.

# Settings tab labels (2.4.2)
setting-keyword-notify-keywords = Słowa kluczowe (jedno na wpis; /regex/flagi dla wyrażenia regularnego)
setting-keyword-notify-whole-words = Tylko całe słowa
setting-keyword-notify-scope = Obserwowane serwery
setting-keyword-notify-scope-option-picked = Wybrane serwery
setting-keyword-notify-scope-option-all = Wszystkie serwery
setting-keyword-notify-servers = Wybrane serwery (identyfikatory)

# `/phoecord keyword` (Android, 5.4.2)
keyword_notify-server = serwer { $id }
keyword_notify-words = Słowa kluczowe: { $words }
keyword_notify-no-words = Nie ma jeszcze słów kluczowych. Użyj `/phoecord keyword action:add word:phoecord`.
keyword_notify-missing = `{ $word }` nie ma na liście.
keyword_notify-bad = `{ $word }` nie może być słowem kluczowym: zaczyna się od # albo nie jest prawidłowym wyrażeniem regularnym.
keyword_notify-usage = Użyj `action:add` lub `action:remove` razem z `word`, `action:list` albo `action:watch` i `action:unwatch` dla serwera, na którym jesteś.
keyword_notify-not-saved = Lista nie została zapisana: { $error }
keyword_notify-no-server = Użyj tego na serwerze, nie w wiadomości prywatnej.
keyword_notify-watch-all = Obserwowane są wszystkie serwery.
keyword_notify-watch-some = Obserwowane serwery: { $count }
keyword_notify-watch-none = Żaden serwer nie jest jeszcze obserwowany. Użyj na nim `/phoecord keyword action:watch` albo wybierz „All servers” w ustawieniach KeywordNotify.
