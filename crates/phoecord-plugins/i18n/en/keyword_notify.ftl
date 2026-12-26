# KeywordNotify: the notification and `/phoecord keywords`.
keyword_notify-plugin-title = KeywordNotify
keyword_notify-invalid = { $count } keyword(s) are not valid regular expressions and are skipped.
keyword_notify-title = "{ $text }" in { $place }
keyword_notify-header = **Last keyword matches**
keyword_notify-line = "{ $text }" in { $place }, { $author }: { $link }
keyword_notify-none = No keyword matches yet.

# Settings tab labels (2.4.2)
setting-keyword-notify-keywords = Keywords (one per entry; /regex/flags for a regex)
setting-keyword-notify-whole-words = Whole words only
setting-keyword-notify-scope = Servers to watch
setting-keyword-notify-scope-option-picked = Picked servers
setting-keyword-notify-scope-option-all = All servers
setting-keyword-notify-servers = Picked servers (ids)

# `/phoecord keyword` (Android, 5.4.2)
keyword_notify-server = server { $id }
keyword_notify-words = Keywords: { $words }
keyword_notify-no-words = No keywords yet. Use `/phoecord keyword action:add word:phoecord`.
keyword_notify-missing = `{ $word }` is not on the list.
keyword_notify-bad = `{ $word }` cannot be a keyword: it starts with # or is not a valid regular expression.
keyword_notify-usage = Use `action:add` or `action:remove` with a `word`, `action:list`, or `action:watch` and `action:unwatch` for the server you are in.
keyword_notify-not-saved = The list was not saved: { $error }
keyword_notify-no-server = Use this in a server, not in a direct message.
keyword_notify-watch-all = Watching every server.
keyword_notify-watch-some = Servers watched: { $count }
keyword_notify-watch-none = No server is watched yet. Use `/phoecord keyword action:watch` in one, or choose "All servers" in the settings of KeywordNotify.
