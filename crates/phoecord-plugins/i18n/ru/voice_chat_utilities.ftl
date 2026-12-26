# VoiceChatUtilities: строки журнала.
voice_chat_utilities-done = { $action } в канале { $channel } завершено: участников { $count }, ошибок { $failed }
voice_chat_utilities-failed = VoiceChatUtilities не удалось выполнить для пользователя { $user }: { $error }

# Settings tab labels (2.4.2)
setting-wait-after = Действий до паузы
setting-wait-seconds = Пауза, секунды

# Пункт меню канала и его окна
menu-voice-tools = Инструменты голоса
voice_chat_utilities-window-count = Участников кроме вас: { $count }
voice_chat_utilities-button-disconnect = Отключить всех
voice_chat_utilities-button-mute = Выключить микрофоны всем
voice_chat_utilities-button-unmute = Включить микрофоны всем
voice_chat_utilities-button-deafen = Выключить звук всем
voice_chat_utilities-button-undeafen = Включить звук всем
voice_chat_utilities-button-move = Переместить всех в…
voice_chat_utilities-no-target = На сервере нет других голосовых каналов.
voice_chat_utilities-not-voice-menu = Это не голосовой канал.
voice_chat_utilities-window-close = Закрыть
# The `/phoecord` answers.
voice_chat_utilities-started = Запущено «{ $action }» для { $count } участников <#{ $channel }>.
voice_chat_utilities-stopped = Остановлено заданий: { $count }.
voice_chat_utilities-idle = Сейчас ни одно действие над голосовым каналом не выполняется.
voice_chat_utilities-status-line = { $action } в <#{ $channel }>: { $done } из { $count }.
voice_chat_utilities-bad-action = Неизвестное действие `{ $action }`. Доступно: disconnect, mute, unmute, deafen, undeafen, move, stop, status.
voice_chat_utilities-need-channel = Укажите голосовой канал: id или упоминание.
voice_chat_utilities-unknown-channel = Канал `{ $channel }` неизвестен.
voice_chat_utilities-not-voice = <#{ $channel }> не голосовой и не трибуна.
voice_chat_utilities-need-target = Для move нужен целевой голосовой канал.
voice_chat_utilities-bad-target = `{ $channel }` не другой голосовой канал этого сервера.
voice_chat_utilities-empty = В <#{ $channel }> никого нет.
voice_chat_utilities-nobody = В <#{ $channel }> никого, кроме вас.
