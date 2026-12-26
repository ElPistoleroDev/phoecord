# VoiceChatUtilities: log lines.
voice_chat_utilities-done = { $action } in channel { $channel } finished: { $count } member(s), { $failed } failed
voice_chat_utilities-failed = VoiceChatUtilities failed to run for user { $user }: { $error }

# Settings tab labels (2.4.2)
setting-wait-after = Actions before a pause
setting-wait-seconds = Pause, seconds

# The channel menu entry and its windows
menu-voice-tools = Voice Tools
voice_chat_utilities-window-count = Members besides you: { $count }
voice_chat_utilities-button-disconnect = Disconnect all
voice_chat_utilities-button-mute = Mute all
voice_chat_utilities-button-unmute = Unmute all
voice_chat_utilities-button-deafen = Deafen all
voice_chat_utilities-button-undeafen = Undeafen all
voice_chat_utilities-button-move = Move all to…
voice_chat_utilities-no-target = This server has no other voice channel.
voice_chat_utilities-not-voice-menu = This is not a voice channel.
voice_chat_utilities-window-close = Close
# The `/phoecord` answers.
voice_chat_utilities-started = Started { $action } for { $count } member(s) of <#{ $channel }>.
voice_chat_utilities-stopped = Stopped { $count } running job(s).
voice_chat_utilities-idle = No voice channel action is running.
voice_chat_utilities-status-line = { $action } in <#{ $channel }>: { $done } of { $count } done.
voice_chat_utilities-bad-action = Unknown action `{ $action }`. Use disconnect, mute, unmute, deafen, undeafen, move, stop or status.
voice_chat_utilities-need-channel = Give the voice channel as an id or a mention.
voice_chat_utilities-unknown-channel = Channel `{ $channel }` is not known.
voice_chat_utilities-not-voice = <#{ $channel }> is not a voice or stage channel.
voice_chat_utilities-need-target = Move needs a target voice channel.
voice_chat_utilities-bad-target = `{ $channel }` is not another voice channel of the same guild.
voice_chat_utilities-empty = Nobody is in <#{ $channel }>.
voice_chat_utilities-nobody = Nobody but you is in <#{ $channel }>.
