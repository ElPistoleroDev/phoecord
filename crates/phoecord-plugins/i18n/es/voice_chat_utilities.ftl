# VoiceChatUtilities: log lines.
voice_chat_utilities-done = { $action } en el canal { $channel } terminado: { $count } miembro(s), { $failed } fallidos
voice_chat_utilities-failed = VoiceChatUtilities falló al ejecutarse para el usuario { $user }: { $error }

# Settings tab labels (2.4.2)
setting-wait-after = Acciones antes de una pausa
setting-wait-seconds = Pausa, segundos

# The channel menu entry and its windows
menu-voice-tools = Herramientas de voz
voice_chat_utilities-window-count = Miembros además de ti: { $count }
voice_chat_utilities-button-disconnect = Desconectar a todos
voice_chat_utilities-button-mute = Silenciar a todos
voice_chat_utilities-button-unmute = Quitar silencio a todos
voice_chat_utilities-button-deafen = Ensordecer a todos
voice_chat_utilities-button-undeafen = Quitar ensordecimiento a todos
voice_chat_utilities-button-move = Mover a todos a…
voice_chat_utilities-no-target = Este servidor no tiene otro canal de voz.
voice_chat_utilities-not-voice-menu = Este no es un canal de voz.
voice_chat_utilities-window-close = Cerrar
# The `/phoecord` answers.
voice_chat_utilities-started = Iniciada la acción { $action } para { $count } miembro(s) de <#{ $channel }>.
voice_chat_utilities-stopped = Detenidas { $count } tarea(s) en curso.
voice_chat_utilities-idle = No hay ninguna acción en curso en el canal de voz.
voice_chat_utilities-status-line = { $action } en <#{ $channel }>: { $done } de { $count } hechos.
voice_chat_utilities-bad-action = Acción desconocida `{ $action }`. Usa disconnect, mute, unmute, deafen, undeafen, move, stop o status.
voice_chat_utilities-need-channel = Indica el canal de voz como id o mención.
voice_chat_utilities-unknown-channel = El canal `{ $channel }` es desconocido.
voice_chat_utilities-not-voice = <#{ $channel }> no es un canal de voz ni de escenario.
voice_chat_utilities-need-target = Mover necesita un canal de voz de destino.
voice_chat_utilities-bad-target = `{ $channel }` no es otro canal de voz del mismo servidor.
voice_chat_utilities-empty = No hay nadie en <#{ $channel }>.
voice_chat_utilities-nobody = No hay nadie más que tú en <#{ $channel }>.
