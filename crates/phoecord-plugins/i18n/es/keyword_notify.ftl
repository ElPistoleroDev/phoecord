# KeywordNotify: the notification and `/phoecord keywords`.
keyword_notify-plugin-title = KeywordNotify
keyword_notify-invalid = { $count } palabra(s) clave no son expresiones regulares válidas y se omiten.
keyword_notify-title = "{ $text }" en { $place }
keyword_notify-header = **Últimas coincidencias de palabras clave**
keyword_notify-line = "{ $text }" en { $place }, { $author }: { $link }
keyword_notify-none = Aún no hay coincidencias de palabras clave.

# Settings tab labels (2.4.2)
setting-keyword-notify-keywords = Palabras clave (una por entrada; /regex/flags para una regex)
setting-keyword-notify-whole-words = Solo palabras completas
setting-keyword-notify-scope = Servidores a vigilar
setting-keyword-notify-scope-option-picked = Servidores elegidos
setting-keyword-notify-scope-option-all = Todos los servidores
setting-keyword-notify-servers = Servidores elegidos (ids)

# `/phoecord keyword` (Android, 5.4.2)
keyword_notify-server = servidor { $id }
keyword_notify-words = Palabras clave: { $words }
keyword_notify-no-words = Todavía no hay palabras clave. Usa `/phoecord keyword action:add word:phoecord`.
keyword_notify-missing = `{ $word }` no está en la lista.
keyword_notify-bad = `{ $word }` no puede ser una palabra clave: empieza por # o no es una expresión regular válida.
keyword_notify-usage = Usa `action:add` o `action:remove` con `word`, `action:list`, o `action:watch` y `action:unwatch` para el servidor en el que estás.
keyword_notify-not-saved = La lista no se guardó: { $error }
keyword_notify-no-server = Úsalo en un servidor, no en un mensaje directo.
keyword_notify-watch-all = Se vigilan todos los servidores.
keyword_notify-watch-some = Servidores vigilados: { $count }
keyword_notify-watch-none = Todavía no se vigila ningún servidor. Usa `/phoecord keyword action:watch` en uno, o elige "All servers" en los ajustes de KeywordNotify.
