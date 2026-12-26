//! 5.4.3: which entries of plugins the menu of a message gets here. The plugins declare them for
//! the desktop's menu (`Manifest::menu`); how they get into Android's is in
//! `phoecord_android_ui::Menus`.

use phoecord_android_ui::{Offer, Opened};
use phoecord_core::{EventKind, MenuKind, MenuWhen, message_facts};
use phoecord_plugins::menu_gate;
use phoecord_plugins::message_logger::{self, MENU_CLEAR_ONE, MENU_REMOVE_DELETED};
use phoecord_transport::Engine;

/// Whether a plugin that runs has entries at all; asked at every batch of drawing.
pub fn any(engine: &Engine) -> bool {
    engine.chain.wants(&EventKind::Ui {
        name: "menu_action",
    })
}

/// The entries for this message. None if what the plugins know of it does not fit the menu: then
/// it may be another message.
pub fn of(engine: &Engine, opened: Opened) -> Vec<Offer> {
    let Opened { message, own } = opened;
    let items = engine.menu_items().into_iter();
    let items = items.filter(|item| item.menu == MenuKind::Message.name());
    items
        .filter_map(|item| {
            let when = item.when.as_deref().map(MenuWhen::from_name);
            let when = when.unwrap_or(Some(MenuWhen::Always))?;
            if !menu_gate::applies_when(&item.plugin, &item.entry, when, message) {
                return None;
            }
            let channel = match (item.plugin.as_str(), item.entry.as_str()) {
                (message_logger::PLUGIN_ID, MENU_REMOVE_DELETED | MENU_CLEAR_ONE) => {
                    let marks = message_logger::shared_marks();
                    let mark = marks.get(message)?;
                    // For a deleted one both would do the same.
                    if mark.deleted && item.entry == MENU_CLEAR_ONE {
                        return None;
                    }
                    let author = marks.author(message);
                    let known = !message_facts::accounts().is_empty();
                    if own && known && author.is_some_and(|id| !message_facts::is_account(id)) {
                        return None;
                    }
                    mark.channel_id
                }
                // Not looked at yet on Android.
                _ => return None,
            };
            Some(Offer {
                plugin: item.plugin,
                entry: item.entry,
                label: item.label,
                channel,
                picture: (item.icon.as_deref() == Some("Trash")).then_some("delete"),
            })
        })
        .collect()
}
