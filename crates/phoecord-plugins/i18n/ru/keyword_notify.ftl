# KeywordNotify: the notification and `/phoecord keywords`.
keyword_notify-plugin-title = KeywordNotify
keyword_notify-invalid = Ключевых слов с ошибкой в регулярном выражении: { $count }; они пропущены.
keyword_notify-title = «{ $text }» в { $place }
keyword_notify-header = **Последние совпадения ключевых слов**
keyword_notify-line = «{ $text }» в { $place }, { $author }: { $link }
keyword_notify-none = Совпадений пока нет.

# Settings tab labels (2.4.2)
setting-keyword-notify-keywords = Ключевые слова (по одному; /regex/флаги для регулярного выражения)
setting-keyword-notify-whole-words = Только целые слова
setting-keyword-notify-scope = Какие серверы смотреть
setting-keyword-notify-scope-option-picked = Выбранные
setting-keyword-notify-scope-option-all = Все
setting-keyword-notify-servers = Выбранные серверы (id)

# `/phoecord keyword` (Android, 5.4.2)
keyword_notify-server = сервер { $id }
keyword_notify-words = Ключевые слова: { $words }
keyword_notify-no-words = Ключевых слов пока нет. Набери `/phoecord keyword action:add word:phoecord`.
keyword_notify-missing = `{ $word }` нет в списке.
keyword_notify-bad = `{ $word }` не может быть ключевым словом: начинается с # или в регулярном выражении ошибка.
keyword_notify-usage = Используй `action:add` или `action:remove` вместе с `word`, `action:list`, либо `action:watch` и `action:unwatch` для сервера, на котором ты сейчас.
keyword_notify-not-saved = Список не сохранился: { $error }
keyword_notify-no-server = Набери это на сервере, а не в личных сообщениях.
keyword_notify-watch-all = Отслеживаются все серверы.
keyword_notify-watch-some = Отслеживается серверов: { $count }
keyword_notify-watch-none = Пока не отслеживается ни один сервер. Набери на нужном `/phoecord keyword action:watch` или выбери «All servers» в настройках KeywordNotify.
