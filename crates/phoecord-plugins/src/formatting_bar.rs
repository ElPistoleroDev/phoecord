//! FormattingBar: a code block button in the bar over selected text, and which buttons it has.
//!
//! PhoeCord's own code. Phoenix shows a small bar over text you select in the message box: bold,
//! italic, underline, strikethrough, quote, code and spoiler. It puts the marks on and takes them
//! off, and keeps the selection and undo right. What it lacks is the code block, which this
//! plugin adds, and a way to leave out buttons you do not use, which its settings give. The
//! loader does both in the client's own list of buttons (`phoecord_loader::hooks::format_bar`,
//! Windows and Linux); here are the settings and the work on the text.

use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};

pub const PLUGIN_ID: &str = "formatting_bar";

const FENCE: &str = "```";

/// A button of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    /// The client's number of the button; the code block's is PhoeCord's.
    pub tag: u8,
    /// The setting that shows it, on by default.
    pub key: &'static str,
    /// The setting's text.
    pub label: &'static str,
}

/// The code block's number: the first the client does not use.
pub const CODE_BLOCK: u8 = 6;
pub const CODE: u8 = 4;
/// The line between two groups of buttons.
pub const DIVIDER: u8 = 0xFE;

/// The buttons as the bar has them, left to right.
pub const BUTTONS: [Button; 8] = [
    button(0, "bold", "setting-formatting-bar-bold"),
    button(1, "italic", "setting-formatting-bar-italic"),
    button(2, "underline", "setting-formatting-bar-underline"),
    button(3, "strikethrough", "setting-formatting-bar-strikethrough"),
    button(0xFF, "quote", "setting-formatting-bar-quote"),
    button(CODE, "code", "setting-formatting-bar-code"),
    button(CODE_BLOCK, "codeBlock", "setting-formatting-bar-code-block"),
    button(5, "spoiler", "setting-formatting-bar-spoiler"),
];

const fn button(tag: u8, key: &'static str, label: &'static str) -> Button {
    Button { tag, key, label }
}

/// The client's buttons `tags` without those `shown` says no to, and with the code block after
/// inline code when `block`. `None` when nothing changes or no button would be left; a list with
/// a number not known here is left alone.
pub fn arrange(tags: &[u8], block: bool, shown: impl Fn(u8) -> bool) -> Option<Vec<u8>> {
    let known = |t: u8| t == DIVIDER || BUTTONS.iter().any(|b| b.tag == t && t != CODE_BLOCK);
    if !tags.iter().all(|t| known(*t)) {
        return None;
    }
    let mut out: Vec<u8> = Vec::with_capacity(tags.len() + 1);
    for &tag in tags {
        if tag == DIVIDER {
            // Not first, not twice.
            if out.last().is_some_and(|t| *t != DIVIDER) {
                out.push(tag);
            }
            continue;
        }
        if shown(tag) {
            out.push(tag);
        }
        if tag == CODE && block && shown(CODE_BLOCK) {
            out.push(CODE_BLOCK);
        }
    }
    if out.last() == Some(&DIVIDER) {
        out.pop();
    }
    (!out.is_empty() && out != tags).then_some(out)
}

/// The selection in order, within the text and on characters' borders.
fn ordered(text: &str, start: usize, end: usize) -> (usize, usize) {
    let on = |at: usize| {
        let mut at = at.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    (on(start.min(end)), on(start.max(end)))
}

/// The fences around a selected piece of code: where the opening one starts and where the closing
/// one ends.
fn fences(text: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let before = text[..start].strip_suffix('\n')?;
    let open = before.rfind(FENCE)?;
    let lang = &before[open + FENCE.len()..];
    let is_lang = lang
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_+-.#".contains(&b));
    // An odd number of fences: the last one opens.
    if !is_lang || before.matches(FENCE).count() % 2 == 0 {
        return None;
    }
    let after = &text[end..];
    let line = usize::from(after.starts_with('\n'));
    // The code's last line may be part of the selection.
    if line == 0 && !text[..end].ends_with('\n') {
        return None;
    }
    after[line..]
        .starts_with(FENCE)
        .then_some((open, end + line + FENCE.len()))
}

/// Whether the selection is the whole code of a code block.
pub fn is_block(text: &str, start: usize, end: usize) -> bool {
    let (start, end) = ordered(text, start, end);
    fences(text, start, end).is_some()
}

/// `text` with the selection made a code block, or taken out of one, and where the selection is
/// then. `None` when it cannot be: it has a code block's fence in it.
pub fn toggle_block(text: &str, start: usize, end: usize) -> Option<(String, usize, usize)> {
    let (start, end) = ordered(text, start, end);
    let code = &text[start..end];
    if let Some((open, close)) = fences(text, start, end) {
        let out = format!("{}{code}{}", &text[..open], &text[close..]);
        return Some((out, open, open + code.len()));
    }
    if code.contains(FENCE) {
        return None;
    }
    let line = if code.ends_with('\n') { "" } else { "\n" };
    let out = format!(
        "{}{FENCE}\n{code}{line}{FENCE}{}",
        &text[..start],
        &text[end..]
    );
    let at = start + FENCE.len() + 1;
    Some((out, at, at + code.len()))
}

pub struct FormattingBar {
    manifest: Manifest,
}

impl FormattingBar {
    pub fn new() -> FormattingBar {
        let mut manifest = Manifest::new(
            PLUGIN_ID,
            "FormattingBar",
            env!("CARGO_PKG_VERSION"),
            "A code block button in the bar over selected text, and which buttons it shows",
        );
        manifest.layers = vec![phoecord_core::Layer::Ui];
        manifest.authors = vec!["Cheterin Group".into()];
        FormattingBar { manifest }
    }
}

impl Default for FormattingBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for FormattingBar {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, _: &EventKind) -> bool {
        false
    }

    fn on_event(&self, _: &mut dyn Host, _: Event<'_>) -> Verdict {
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [u8; 8] = [0, 1, 2, 3, DIVIDER, 0xFF, CODE, 5];

    #[test]
    fn the_code_block_goes_after_code_and_buttons_can_be_left_out() {
        let with = |block, off: &[u8]| arrange(&ALL, block, |t| !off.contains(&t));
        assert_eq!(
            with(true, &[]),
            Some(vec![0, 1, 2, 3, DIVIDER, 0xFF, CODE, CODE_BLOCK, 5])
        );
        assert_eq!(with(false, &[]), None, "as it was");
        assert_eq!(with(true, &[CODE_BLOCK]), None);
        assert_eq!(
            with(true, &[CODE]),
            Some(vec![0, 1, 2, 3, DIVIDER, 0xFF, CODE_BLOCK, 5])
        );
        // No divider without buttons on both sides of it.
        assert_eq!(with(false, &[0, 1, 2, 3]), Some(vec![0xFF, CODE, 5]));
        assert_eq!(with(false, &[0xFF, CODE, 5]), Some(vec![0, 1, 2, 3]));
        // No button at all: the client's own bar.
        assert_eq!(arrange(&ALL, true, |_| false), None);
        // The short bar has no code, so no code block.
        assert_eq!(arrange(&[0, 1, 2, 3, DIVIDER, 5], true, |_| true), None);
        // A button of a newer client.
        assert_eq!(arrange(&[0, 1, 9], true, |t| t != 0), None);
        assert_eq!(arrange(&[0, 1, CODE_BLOCK], true, |t| t != 0), None);
    }

    #[test]
    fn a_selection_becomes_a_code_block_and_comes_out_again() {
        for (text, start, end) in [
            ("abc", 0, 3),
            ("a b c", 2, 3),
            ("a\nb\nc", 2, 4),
            ("при\nвет", 0, 13),
            ("ab", 1, 1),
            ("```x```\nabc", 8, 11),
        ] {
            assert!(!is_block(text, start, end), "{text:?}");
            let (made, s, e) = toggle_block(text, start, end).unwrap();
            assert_eq!(made[s..e], text[start..end]);
            assert!(is_block(&made, s, e), "{made:?}");
            assert_eq!(
                toggle_block(&made, e, s),
                Some((text.to_owned(), start, end)),
                "back, selected from the end too"
            );
        }
        assert_eq!(toggle_block("a b c", 2, 3).unwrap().0, "a ```\nb\n``` c");
        assert_eq!(toggle_block("a\nb\nc", 2, 4).unwrap().0, "a\n```\nb\n```c");
    }

    #[test]
    fn a_block_with_a_language_comes_out_whole_and_one_inside_is_left() {
        let text = "x\n```rust\nfn a() {}\n```\ny";
        let at = text.find("fn").unwrap();
        assert!(is_block(text, at, at + 9));
        assert_eq!(
            toggle_block(text, at, at + 9),
            Some(("x\nfn a() {}\ny".into(), 2, 11))
        );
        assert!(!is_block(text, at, at + 4), "a part of the code");
        assert_eq!(toggle_block(text, 0, text.len()), None);
        // Out of range, or inside a character.
        assert_eq!(toggle_block("я", 1, 99).unwrap().0, "```\nя\n```");
    }
}
