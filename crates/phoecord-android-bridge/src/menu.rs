//! 5.4.3: a press on a plugin's entry in the menu of a message.

use phoecord_transport::menu::MenuClick;

use crate::Bridge;

impl Bridge {
    /// Tells `plugin` that its entry was pressed for a message, as the desktop's menu does. What
    /// it queues for the client waits in [`Bridge::take_events`] of `guest`, whose menu it was.
    pub fn menu_action(
        &self,
        guest: i64,
        plugin: &str,
        entry: &str,
        channel_id: u64,
        message_id: u64,
    ) -> Result<(), String> {
        let click = MenuClick::Message {
            channel_id,
            message_id,
        };
        // Where it may wait for Discord, for as long as a timer does.
        self.asks.event_starts();
        let effects = self.engine.menu_action(plugin, entry, click)?;
        self.keep(Some(guest), effects);
        Ok(())
    }
}
