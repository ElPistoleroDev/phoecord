//! What of Discord's own texts the recorder may write down ([`crate::record`]): words of the list
//! below, and nothing else. A text can hold a message, a name or a number of somebody, and by its
//! look alone `message.john` cannot be told from `message.copy`. So a word that is not in the list
//! becomes `?`, digits become `#`, and the list grows by hand.

/// Words of interfaces, in small letters.
const WORDS: &[&str] = &[
    "about",
    "absolute",
    "accept",
    "accessory",
    "account",
    "action",
    "actions",
    "activities",
    "activity",
    "add",
    "alert",
    "all",
    "app",
    "appearance",
    "apps",
    "around",
    "arrow",
    "at",
    "attach",
    "attachment",
    "attachments",
    "audio",
    "author",
    "auto",
    "autocomplete",
    "avatar",
    "back",
    "backdrop",
    "badge",
    "badges",
    "ban",
    "banner",
    "bar",
    "baseline",
    "bell",
    "between",
    "bio",
    "block",
    "board",
    "body",
    "boost",
    "bot",
    "bottom",
    "box",
    "burst",
    "button",
    "call",
    "camera",
    "cancel",
    "card",
    "caret",
    "category",
    "center",
    "channel",
    "channels",
    "chat",
    "check",
    "chevron",
    "circle",
    "clock",
    "close",
    "code",
    "color",
    "column",
    "command",
    "composer",
    "connections",
    "container",
    "content",
    "context",
    "copy",
    "create",
    "crown",
    "custom",
    "dark",
    "day",
    "debug",
    "delete",
    "deleted",
    "detail",
    "details",
    "developer",
    "dialog",
    "dismiss",
    "divider",
    "dm",
    "dms",
    "down",
    "download",
    "draft",
    "drag",
    "edit",
    "edited",
    "editor",
    "embed",
    "emoji",
    "emojis",
    "end",
    "error",
    "evenly",
    "expression",
    "favorite",
    "field",
    "file",
    "fill",
    "filter",
    "first",
    "flex",
    "folder",
    "footer",
    "forward",
    "friend",
    "friends",
    "gallery",
    "gif",
    "gift",
    "grid",
    "group",
    "guild",
    "guilds",
    "handle",
    "header",
    "heading",
    "hide",
    "hint",
    "history",
    "home",
    "horizontal",
    "ic",
    "icon",
    "id",
    "ignore",
    "image",
    "info",
    "input",
    "invite",
    "item",
    "items",
    "jump",
    "keyboard",
    "kick",
    "large",
    "last",
    "launcher",
    "leave",
    "left",
    "light",
    "link",
    "list",
    "logout",
    "long",
    "mana",
    "mark",
    "max",
    "media",
    "medium",
    "member",
    "members",
    "mention",
    "menu",
    "message",
    "messages",
    "mic",
    "min",
    "modal",
    "more",
    "mute",
    "mutual",
    "name",
    "navigation",
    "new",
    "next",
    "night",
    "nitro",
    "normal",
    "note",
    "notes",
    "notification",
    "notifications",
    "open",
    "option",
    "options",
    "original",
    "overlay",
    "page",
    "panel",
    "picker",
    "pin",
    "pins",
    "placeholder",
    "play",
    "plus",
    "poll",
    "popout",
    "popover",
    "presence",
    "press",
    "prev",
    "preview",
    "previous",
    "profile",
    "pronouns",
    "quick",
    "reaction",
    "reactions",
    "read",
    "redo",
    "remove",
    "reply",
    "report",
    "resend",
    "retry",
    "right",
    "role",
    "roles",
    "row",
    "save",
    "screen",
    "scroll",
    "search",
    "section",
    "select",
    "send",
    "server",
    "servers",
    "settings",
    "share",
    "sheet",
    "show",
    "sidebar",
    "small",
    "soundboard",
    "space",
    "spacearound",
    "spacebetween",
    "spaceevenly",
    "speak",
    "speech",
    "stack",
    "star",
    "start",
    "status",
    "sticker",
    "stickers",
    "stretch",
    "suggestion",
    "suggestions",
    "super",
    "suppress",
    "swipe",
    "switch",
    "tab",
    "tabs",
    "tag",
    "tags",
    "text",
    "theme",
    "thread",
    "threads",
    "thumbnail",
    "timestamp",
    "title",
    "toast",
    "toggle",
    "toolbar",
    "tooltip",
    "top",
    "translate",
    "trash",
    "tts",
    "typing",
    "unblock",
    "undo",
    "unignore",
    "unpin",
    "unread",
    "up",
    "upload",
    "user",
    "username",
    "users",
    "vertical",
    "video",
    "view",
    "voice",
    "wrap",
    "wrapper",
];

const LONGEST: usize = 80;

fn known(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    WORDS.binary_search(&word.as_str()).is_ok()
}

/// `text` with only the words of the list left: `message.8812.row` gives `message.#.row`. `None`
/// when it is no name of something on the screen: it is long, has a space or any letter that is
/// not a plain one, or does not start with a word of the list.
pub fn masked(text: &str) -> Option<String> {
    let separator = |c: char| "._-:/".contains(c);
    if text.len() > LONGEST
        || !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || separator(c))
    {
        return None;
    }
    if !known(text.split(separator).next()?) {
        return None;
    }
    let mut out = String::new();
    // The separator in front of the word that comes next.
    let mut before = None;
    for word in text.split_inclusive(separator) {
        let (word, after) = match word.strip_suffix(separator) {
            Some(short) => (short, word.chars().last()),
            None => (word, None),
        };
        let shown = if word.is_empty() || known(word) {
            word
        } else if word.bytes().all(|b| b.is_ascii_digit()) {
            "#"
        } else {
            "?"
        };
        // Several unknown words in a row are one, so not even their number is told.
        if shown != "?" || !out.ends_with('?') {
            out.extend(before);
            out.push_str(shown);
        }
        before = after;
    }
    Some(out)
}

/// A name of Discord's program (a kind of view, a property, an event) as it stands, or `?` when
/// it does not look like one.
pub fn program_name(name: &str) -> &str {
    let fits = (1..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b"-_".contains(&b));
    if fits { name } else { "?" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_plain() {
        assert!(WORDS.is_sorted_by(|a, b| a < b));
        for word in WORDS {
            assert!(word.bytes().all(|b| b.is_ascii_lowercase()), "{word}");
        }
    }

    #[test]
    fn only_words_of_the_list_are_left() {
        for (text, shown) in [
            ("settings.row.logout", "settings.row.logout"),
            ("message.1234567890123456.row", "message.#.row"),
            ("message.john.doe.copy", "message.?.copy"),
            ("user/JohnDoe99", "user/?"),
            ("ic_mana_trash", "ic_mana_trash"),
            ("ic_mana_reply_all_24px", "ic_mana_reply_all_?"),
            ("Message-Menu", "Message-Menu"),
        ] {
            assert_eq!(masked(text).as_deref(), Some(shown), "{text}");
        }
        for text in [
            "",
            "john.message",
            "1234567890.message",
            "copy that to me",
            "reply.привет",
            "mfa.abcdef",
            &"row.".repeat(30),
        ] {
            assert_eq!(masked(text), None, "{text}");
        }
    }

    #[test]
    fn names_of_the_program_have_no_digits_and_no_spaces() {
        assert_eq!(program_name("textInput"), "textInput");
        assert_eq!(program_name("bottom-sheet"), "bottom-sheet");
        for odd in ["", "a b", "user123", "-x", &"a".repeat(41), "é"] {
            assert_eq!(program_name(odd), "?");
        }
    }
}
