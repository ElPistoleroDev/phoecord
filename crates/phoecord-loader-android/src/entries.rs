//! 5.4.3: which entries of plugins the menu of a message gets here. The plugins declare them for
//! the desktop's menu (`Manifest::menu`); how they get into Android's is in
//! `phoecord_android_ui::Menus`.

use phoecord_android_ui::{Offer, Opened};
use phoecord_core::{EventKind, MenuKind, MenuWhen, message_facts};
use phoecord_plugins::menu_gate;
use phoecord_plugins::message_logger::{self, MENU_CLEAR_ONE, MENU_REMOVE_DELETED};
use phoecord_plugins::translate::{self, MENU_TRANSLATE};
use phoecord_plugins::view_raw::{self, MENU_VIEW};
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
            let place = message_facts::shared().place(message);
            let ((channel, author), waits) = match (item.plugin.as_str(), item.entry.as_str()) {
                (message_logger::PLUGIN_ID, MENU_REMOVE_DELETED | MENU_CLEAR_ONE) => {
                    let marks = message_logger::shared_marks();
                    let mark = marks.get(message)?;
                    // For a deleted one both would do the same.
                    if mark.deleted && item.entry == MENU_CLEAR_ONE {
                        return None;
                    }
                    let place = (Some(mark.channel_id), marks.author(message));
                    (place, false)
                }
                (translate::ID, MENU_TRANSLATE) | (view_raw::PLUGIN_ID, MENU_VIEW) => (place, true),
                // Not looked at yet on Android.
                _ => return None,
            };
            let known = !message_facts::accounts().is_empty();
            if own && known && author.is_some_and(|id| !message_facts::is_account(id)) {
                return None;
            }
            Some(Offer {
                plugin: item.plugin,
                entry: item.entry,
                waits,
                label: item.label,
                // Not told of it: a page the client kept from an earlier start.
                channel: channel?,
                picture: (item.icon.as_deref() == Some("Trash")).then_some("delete"),
            })
        })
        .collect()
}
